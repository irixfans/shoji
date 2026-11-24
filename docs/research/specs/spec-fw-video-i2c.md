# O2 PROM `firmware` segment (4.18): the flat-panel and monitor i2c bus, and the video chips' timing set-up

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-video-i2c.md (commit 7e43e2f8).

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`) and from the stock request
trace of it on QEMU's `o2` (R10000 offering, console=d, AutoLoad=No) up to the first `Option? `. Addresses are
run-time addresses. Grades: **established** = read in the instructions and either seen in the trace or
reproduced by replaying the recorded accesses; **observed** = seen in the trace only; **inferred** = what a
register, value or name means; **not run** = read in the instructions, never executed by the stock boot.
4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{crime_i2c,crime_i2c_regs}.rs` (this part) and
`{video_i2c_config,video_i2c_config_regs}.rs` (the second part).

# Part 1: the graphics engine's two i2c line registers (`0x810101e0` to `0x81011898`)

## Bus and registers

The routines take a base address (the graphics engine's register block, `0xb6000000` in the stock boot) and bit-bang
two buses through two word registers: offset 8 is the monitor's DDC bus, offset `0x10` the flat panel's bus
(**established**: the trace shows every access at these two offsets and nothing else). Both registers work the
same way, as QEMU's model of the engine implements them: a write of bit 0 set pulls SDA low, bit 1 set pulls SCL
low, clear releases the line (open drain); a read returns the same two bits with 1 meaning the line is low (SDA
bit 0, SCL bit 1), so a released line reads 0 (**established**: the stock accesses replay against the
rebuilt code, see Tests). Every line change is followed by a 10 microsecond delay. The GBE page records a reset value of 1 for both registers, which does not fit this polarity unless reset leaves the lines low. That conflict is an open item, not resolved here.

Values written, in the order the routines use them: start condition 0, 1, 3 (SCL and SDA high, SDA low, SCL low);
stop condition 3, 1, 0; a one bit 2, 0, then 2 again after SCL has been seen high; a zero bit 3, 1, then 3.
The DDC stop condition waits an extra 5 microseconds after each of its first two writes (**established**).

## Common behaviour

- **Waiting for SCL** (a slow device holds it low): read; if low, retry up to 60 more times with a 1 microsecond
  delay in between, so 61 reads in all, then give up. The DDC copy prints ` # ` at every failed read and
  `i2c_sync_clk: Slow dev.` on giving up; the panel copy prints only `i2cfp_sync_clk: Slow dev.`. Both go through
  the print routine at `0x81045d80` with level 6, and only if a word at `0x81055870` is non-zero. Nothing in the
  image writes that word and the stock boot reads zero: no print happens (**established**, zero in the image
  and never stored).
- **Waiting for the acknowledge**: after the eighth bit, SDA released and SCL released; the byte is
  acknowledged when SDA reads low. The routine reads up to 1001 times, 1 microsecond apart (**established**:
  the trace shows runs of 1002 reads, the SCL read before it counted).
- **Sending a byte** (DDC `0x810109cc`, panel `0x81010d18`): eight bits, most significant first, then the
  acknowledge wait. A failure at any step stops and starts again and resends the byte from its first bit: the
  DDC copy gives up after the fourth failure and returns 1 (0 for success), the panel copy after the fifth and
  returns 0 (1 for success) (**established**: four and five attempts in the trace). After the last failure
  both send a stop condition. The DDC copy waits 10 microseconds between the SCL wait and the acknowledge reads, the panel copy does not.
- **Reading a byte** (DDC `0x81010eb4`, panel `0x81010fb8`): SCL low with SDA released, then per bit release SCL,
  wait for it, sample, SCL low; the sampled bit is 1 when the register read shows SDA released. The byte is shifted
  in with two stores per bit, shifted and then or-ed (**inferred** from the instructions; the stock boot never
  reaches a byte read, no device answers). The DDC copy then sends an acknowledge (SDA low for one SCL pulse)
  and returns 0, 1 after a stop if SCL is stuck; the panel copy sends a not-acknowledge pulse and returns 1,
  0 after a stop on failure.

## Monitor scan, `0x810101e0` (`crime_i2c_flatpanel_scan`; established, run)

Arguments: base, a 128-byte buffer. Clears the buffer, sends a stop condition and repeats the stop until both
lines read released, at most 26 times (returns 1 if never). After 100 microseconds: start, send `0xa0`, send 0,
start again, send `0xa1`, then read 128 bytes (each acknowledged). Any failed step sends a stop and returns 1;
a failed first start returns 1 without one. After the 128 bytes: stop, and the result is 0 when the first eight
bytes are the EDID header `00 ff ff ff ff ff ff 00` (checked by `0x81010348`, `crime_i2c_helper_a`, returns 1 for
a match), 1 otherwise. The stock boot gets 1: the four attempts to send `0xa0` run out after about 4000
register reads (**established**).

## Panel identification, `0x810103d4` (`crime_i2c_fp_probe`; established, run)

Argument: base. Prints `crime_i2cFpProbe: Entered.` (verbose only), stops the panel bus up to 26 times until both
lines read released (returns 0 if not), then reads the port expander at `0x70`: start, address `0x71`, one byte,
stop. The panel id is the byte's top three bits: 2 or 3 is the Mitsubishi Corona (returns `0x82`), 4 the
ichiban (`0x83`), 5 the 7of9 (`0x84`), anything else prints `Unknown panel id %d` and returns 0. The stock boot
returns 0: the address byte is never acknowledged (**established**).
`0x81010564` (`crime_i2c_start_wait`, named here `probe_device_7e`) does the same one-byte read from address
`0x7f` (`0x7e` with the read bit) and returns 1 when it answers (**established**, returns 0 in the stock boot).

## Panel control (`0x810110b8` to `0x81011898`; not run, the boot finds no panel)

The routines keep eight words of state (**inferred** meaning, from the stores and the command routine): the
step the brightness counter is at (0 to 100), four register values, a flag taken from bit 5 of the control value
(1 after start-up), the mode line (0 or 1), and a pointer to `0x8101120c`, the routine that puts the expander
in its all-high state. The state sits at `0x81060c20`; the rebuilt code keeps it in a static.

- `0x810110b8` (`crime_i2c_fn_0110b8`): resets the state, then writes `0xe7` to the expander, `0xf6` to registers 0
  to 3 of the register chip at `0x82`, `0xce` to its register 8, steps the brightness up 100 times and clears the
  mode line. Returns 1 only if every write was acknowledged.
- `0x8101120c` writes `0xff` to the expander; `0x810111c4` reads the expander and writes it back with bit 2 set;
  `0x81011230` with bit 2 cleared. Callers use the pair for the 7of9 panel (**inferred**).
- Brightness up (`0x81011274`) and down (`0x81011370`) (inferred, read once): repeat count times a four-step pulse on the expander
  (up `0xe6 0xe4 0xe6 0xe7`, down `0xe2 0xe0 0xe2 0xe7`, each with bit 3 added when the mode line is on) and
  move the counter one step, not past 100 or below 0.
- `0x81011468`, `0x810114d8`, `0x81011548`, `0x810115b8`: remember a value, then write it to register 0, 1, 2 or 3
  of the chip at `0x82` (start, address `0x82`, register number, value, stop). `0x81011628` does the same for
  register 8, remembering whether bit 5 of the value was set (inferred, read once).
- `0x810116b4`: turns the mode line on (`0xef` to the expander) or off (`0xe7`) and remembers it (inferred, read once).
- `0x81011704` (`crime_i2c`): command interface over a three-word request (command, pointer to an argument word,
  result). Commands 0 start-up, 1 all-high, 2 and 3 brightness up and down by the argument, 4 to 7 set register 0
  to 3, 8 set register 8, 9 to 14 read back counter, registers, flag, 15 set the mode line, 16 read it back; the
  result goes in the third word and the routine returns 0. Any other command prints `crime_i2c: Unknown command
  %d` (always, not only when verbose) and returns 7. Established for the dispatch bound and commands 0 to 8; the read-back
  commands (9 to 16) are inferred, read once. Nothing in the image calls it: the whole segment was searched for the address
  as a call, an immediate and a data word, and none holds it (**established**).

What a device at `0x70` or `0x82` is, and what each bit of the expander does, is **unknown**; the names in the
rebuilt code follow how the values are used.

## Tests

`crime_i2c.rs` has host tests with a small i2c simulator behind the two registers (EEPROM, expander, register
chip, a clock-stretching device). One test replays the 14,591 stock accesses to the two registers
(`tests/crime_i2c_stock.txt`, run-length encoded; the trace folds immediately repeated identical reads, which are
expanded) through the monitor scan, the panel probe and `probe_device_7e` in the stock order and requires the same
reads and writes, the same number of acknowledge polls, and nothing left over.

# Part 2: A/V timing and the video chips (`0x810018f0` to `0x81002a48`)

## What the stock boot does (established, run)

The init chain calls `apply_av_timing` (`0x81002708`, no arguments) once, after the services are up and before the
memory size is read. On QEMU's `o2` with console=d and the factory environment, `getenv("videotiming")` returns
nothing, so the timing lookup (`0x810018f0`) answers -1 and the routine takes its first error exit: it sets
`videostatus` to `illegal_env_var` through `env_set` (name, value, mode 0). No device is touched; the trace has no
request from this range (**established**). Everything below this heading except the timing lookup and the error
exit is **not run**, read from the instructions.

## Variables (`0x810018f0` to `0x81001b44`; the first established, the rest not run)

Each routine reads one variable and returns a code, or -1 for an unset variable or an unknown value:

| Variable | Values (case-insensitive) | Code |
|---|---|---|
| `videotiming` | `ntsc` (the first four letters are compared), `pal` (three) | 0, 1 |
| `videoinput` | `composite`, `svideo`, `digital`, `loopback` | 0, 1, 4, 8 |
| `videooutput` | `image`, `black`, `colorbars` | 10, 20, `0x814` |
| `videogenlock` | `internal`, `external`, `analog`, `digital` | 0, `0x40`, `0x80`, `0xc0` |

Three one-instruction return stubs follow (`0x81001b44`, `0x81001b4c`, `0x81001b54`); nothing calls them.

## The MACE i2c controller as the code drives it (inferred from the code, checked against QEMU's model of the controller)

Two doublewords at `0xbf330010` (control when written, status when read) and `0xbf330018` (data). Status bits the
code tests: bit 0 the bus is owned, bit 4 a byte is in progress, bit 5 the last byte was not acknowledged, bit 7
error. Control: bit 0 keeps the bus (writing it clear forces the bus idle), bit 1 receives, bit 2 holds the bus
after a byte. Writing a data byte while idle starts a transfer with that byte as address and read flag; a data read
returns a received byte; a transfer ends after a byte unless the hold bit is set. The routines:

- wait for a byte (`0x81001b5c`): up to 200 status reads, between them a counted spin of 20, until bit 4 clears; 8 on timeout.
- after a byte (`0x81001be0`, optionally waits for bit 4 first and answers -1 if that times out): bit 5 clear
  means done; otherwise 200 spin-and-read rounds, 8 on timeout.
- take the bus (`0x81001ce0`): when idle write the command; when owned, write it with bit 0 clear, spin 50, read
  status until bit 0 clears (200 rounds, 8 on timeout) and check bit 7 (8 if set).
- read a register (`0x81001df4`): take the bus (5), send the chip's address; for a chip that reads by register
  number, send it with the hold dropped, take the bus again; send the address with the read bit, control 3,
  wait for the byte, read data, write control 0. Returns the data word, -1 on a failed step, 8 on a timeout at the
  end (so a chip can be told from no chip by the result being -1, which the data word could in principle equal).
- send address and register (`0x81001fd0`): take the bus (4, hold), send address, send the register; retried up
  to five more times while a step answers 3, which none of the routines it calls produce (**inferred**).
- write a register (`0x810020cc`): send address and register, control 1 (drop the hold), send the value.
- write all registers (`0x810021c8`): per register of the table, skipping entries whose flag byte has bit 0, 2
  or 3 set; chips with flag bit 0 get the values in one held transfer (address and first register once, then a
  byte per register, the hold dropped before the last byte of a run), a gap in the table ends the run; others get
  a register write each.

## The chips and tables (inferred meaning; values copied from the image into `video_i2c_config_regs.rs`)

Two chips: address `0x48` with registers 0 to `0x1f` (probed through register `0x1f`, reads by register number)
and address `0x88` with registers `0x3a` to `0x7d` (probed by a read of its current register). Each register entry
is four bytes: number, value for NTSC, value for PAL, flags. The descriptor words not used by the code (two bytes at
the start and a byte at +5) were not read. What the chips are is **unknown**.

Four tables of doublewords go to the MACE video blocks: seven for the inputs (NTSC, PAL), eight for the output.
`load_video_block` writes zero to offsets 0 and `0x10` of a block, then the doublewords: for an input block entries
0, 0, 1, 2, 3, 4, 4, 5, 6 go to offsets `0x30 0x48 0x38 0x50 0x28 0x40 0x58 0x20 0x10` (entries 0 and 4 each twice);
for the output block entries 0, 0, 1, 2, 3, 4, 5, 6, 7 go to `0x30 0x40 0x38 0x48 0x28 0x20 0x10 0x50 0x58`. The input
blocks are at `0xbf100000` and `0xbf180000`, the output block at `0xbf200000`.
The offsets are read from the instructions.

## `apply_av_timing` (`0x81002708`; not run past the first error exit)

1. Read `videostatus`; look up timing, input, output and genlock in that order, stopping at the first -1.
2. If any is -1: set `videostatus` to `illegal_env_var` (unless it already holds that) and return.
3. Probe the 0x88 chip, then the 0x48 chip; if either is absent set `videostatus` to the text `av_error` and return.
4. Take the NTSC or PAL tables. Input bit 0 set (svideo): or 7 into register 2 and `0x80` into register 9 of the 0x48
   chip's table entries for this timing, and count the input down by one. Output bit `0x800` set (colorbars): set
   the 0x88 chip's register `0x3a` entry to `0x80` and drop the bit.
5. Or the input into the seventh input doubleword, and output or genlock into the sixth output doubleword. If
   `videovhw_cfg` is set, convert it with the 64-bit string conversion into the eighth output doubleword.
6. Load the two input blocks and the output block; write all registers of the 0x88 chip, then the 0x48 chip; route
   the genlock: for genlock `0x80` set bit 3 of 0x88 register `0x61` and pulse bit 7 of 0x48 register `0x0e`,
   otherwise clear bit 3 of register `0x61`.
7. Set `videostatus` to `inited`.

The tables are changed in place and the changes stay: a second call ors again.

## Stock quirks the rebuild keeps or has to choose about

- The final step compares a stack word with `inited` before setting `videostatus`. The word is the
  `videovhw_cfg` value (a stack slot the routine fills for the conversion), not the status: with `videostatus`
  set the status is only left alone when `videovhw_cfg` itself reads `inited`. On the two error exits the same slot
  has not been written yet and holds whatever an earlier call left on the stack. The rebuild compares the status
  there (the evident intent) and does not read through a null pointer; both differ from stock only for a
  `videostatus` that is already set, which the factory environment does not have.
- The register-table search (`0x8100237c`) first tries the entry at an index taken from an uninitialised stack
  byte and falls back to a walk from the first entry. The rebuild walks.
- A chip whose probe register is not in its table makes stock read through a null entry pointer; the rebuild
  reports the chip absent. Both tables hold their probe registers.

## Tests

`video_i2c_config.rs` has host tests with a model of the controller and two chips: the variable codes, the
factory-environment path (one `env_set`, no controller access), the exact controller access order of a register
write, absent chips, the timeouts, whole-chip register writes (one transfer per run, bus released), the single-register
path, and the full set-up for NTSC with svideo, colorbars, analog genlock and a `videovhw_cfg`, and for PAL.

## Open items

- The GBE i2c register polarity: the PROM writes 1 to pull a line low, but the GBE page records a reset value of 1 for both registers. Which polarity the hardware follows is unknown.
