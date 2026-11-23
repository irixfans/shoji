# O2 PROM `firmware` segment (4.18): the environment store, flash segment finder, DS2502 ID chip, CPU clock and power-request poll

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-*.md (commit 41f1dda3).

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`) and from the stock
request trace of it on QEMU's `o2` (R10000 offering, console=d, AutoLoad=No) up to the first `Option? `.
Addresses are run-time addresses. Grades: **established** = read in the instructions and either seen in
the trace or reproduced by running the stock routine under an emulator against recorded inputs;
**observed** = seen in the trace only; **inferred** = what a register, value or name means; **not run** =
read in the instructions, never executed by the stock boot. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{env_core,flash_segment_find,ds2502_onewire,cpu_clock,rtc_init_poll}.rs`.

## Who calls what (established, by call sites)

The main entry (`0x81000370`) calls the RTC extended-control set-up (`0x81002e84`), then `env_init`
(`0x8100a710`), then the display chain. `env_init` is the only caller of the segment finder. The poll
(`0x81003130`) has one caller, the idle routine every console wait loop reaches. `getenv` has 79 callers.
`setenv` in normal mode has 18 (boot, single, console open, unsetenv, menu actions, the loaders);
the forcing variant 12 (resetenv, passwd, resetpw, the graphics driver, and the environment code itself).
The ID-chip thunk is called three times by the Ethernet controller code, after the environment set-up.

## Flash segment finder (`0x810253f0` to `0x810256c4`; established)

The flash area is a four-word descriptor (`0x81054f58`): start `0xbfc00000`, end `0xbfc80000`, step
`0x100`, size `0x80000`. A header is valid when its address is a multiple of the step, the word at +8 is
`SHDR`, the length at +12 is a multiple of 4 and the sixteen words from +0 to +0x3c sum to zero (modulo
2^32). The body is valid when the words from +0x40 up to the segment's end, rounded up to 4, sum to zero.

Next header after `cur`: with no `cur`, the area's start; with a `cur` whose header is not valid, `cur`
plus one step; with a valid one, `cur` plus its length rounded up to a multiple of the step. The walk
repeats until the position is at or past the end, or has a valid header. At the end, or when the name
length byte at +16 is zero, the answer is none. Matching: the name's length (byte at +16) must equal the
wanted name's length, and the wanted name must equal the bytes at +20 for that many bytes. The finder
returns the first match whose body is also valid, continuing from each rejected one; a third argument
names where to start (none for the first call). The flash reads leave no request in the trace.

A length below 0x40 makes the body walk run past the segment, as in the stock code, which has no guard
(not exercised). Callers: `env_init` only.

## Environment (`0x8100a560` to `0x8100aec8`, `0x81040810` to `0x81040ad4`)

### The env segment (established; matches `tools/pack/pack.py` and the trace)

Flash offset `0x4000`, run-time address `0xbfc04000`. Length `0x3f0` as written by the PROM. Words are
big-endian.

| Offset | Content |
|---|---|
| `0x00` | eight zero bytes |
| `0x08` | `SHDR` |
| `0x0c` | segment length (`0x3f0`) |
| `0x10` | name length 3, version length 4, two zero bytes |
| `0x14` | `env`, zero filled to `0x34` |
| `0x34` | `v1.0`, zero filled to `0x3c` |
| `0x3c` | header balance word |
| `0x40` | `NAME=VALUE` strings, each ended by a zero byte, ended by an empty string; the unused tail |
| length - 4 | body balance word |

The factory image's own env segment is `0x400` bytes with an empty body. The save path needs a body of at
least 940 bytes (length at least `0x3ec`) and stops with an assertion otherwise.

### Default table (`0x810552f4`; established)

Twenty-six rows of name, default, and a zero word. Ten have a default; the rest hold a pointer to an
empty string. A lookup of a known name without a default therefore yields an empty string, not none.

| Name | Default | Name | Default |
|---|---|---|---|
| OSLoadOptions | | SystemPartition | |
| OSLoadPartition | | OSLoader | |
| OSLoadFilename | | AutoLoad | Yes |
| rbaud | | console | g |
| diagmode | | diskless | 0 |
| nogfxkbd | | keybd | |
| lang | | scsiretries | |
| scsihostid | | dbaud | 9600 |
| pagecolor | | volume | 80 |
| sgilogo | y | nogui | |
| monitor | h | passwd_key | |
| netpasswd_key | | TimeZone | PST8PDT |
| netaddr | 192.0.2.1 | crt_option | 1 |

(The table is in that order, left to right and down. 4.8's table has 25 rows, with no `crt_option`, and nine defaults, against 26 rows and ten defaults in 4.18.) The stored order of a freshly created segment is
the order the defaults are set: AutoLoad, console, diskless, dbaud, volume, sgilogo, monitor, TimeZone,
netaddr, crt_option.

### Mirror and read-only table (`0x81055438`; established)

Six rows of name, address of a word, flags, then a row with no name. Names are matched without regard to
case. Flag 1: read-only, a set returns 2 unless forced. Flag 2: the value is parsed (decimal; `0x` hex; leading zero octal; `0b` binary; a leading minus negates) into the word, or the word is zeroed for an empty value.
DEBUG, VERBOSE and _udpcksum (words at `0x810720d0`, `0x810720d4`, `0x810720d8`) have flag 2; gfx,
cpufreq and eaddr have flag 1 and no word. The variable is also kept in the table either way.

### String table and statics (established)

The environment's string table (`0x81072438`) is `0x470` bytes: 47 pointer slots (the list ends with a
null), a 940-byte pool from +0xbc, the pool's next free byte at +0x468 and the entry count at +0x46c.
Entries point into the pool. The stock code keeps three more words: the segment pointer (`0x81060a30`), the
mirror row being examined (`0x81060a34`, stored on every step of the scan and read nowhere else) and the
pointer `getenv` reads the table through (`0x81072430`, null until the load is finished, so a `getenv`
during the load finds nothing). The `eaddr` text lives at `0x8105548c`, 18 bytes, initially
`ff:ff:ff:ff:ff:ff`. A second table at `0x810728a8` and the routines that copy to and from it have no
callers.

### `env_init` (`0x8100a710`)

1. Initialise the string table. Find the segment named `env` with the finder; store the pointer.
2. If there is none, or its first body byte is zero: the defaults path. Else the load path.
3. Store the table pointer for `getenv`; call the console selector with 0.
4. Ask the clock routine for the cpufreq text; when non-null, force-set `cpufreq` to it.
5. Format the ID chip's address into the eaddr text and force-set `eaddr` to it.

**Load path** (`0x8100ad5c`): asserts the segment pointer is set and the table empty ("flashSeg",
"environ_str.strcnt==0", line 512 and 513 of env.c). Clears the segment pointer, so the sets that follow
cannot rewrite the flash. For each stored string, in order: copy the name part, set it with the value part
in normal mode (a failure prints "Could not set environment variable %s\n" with the string). Restores the
pointer. Then for each default row in table order whose name is not in the table and which has a default,
force-set it (a failure prints "Could not set NVRAM variable %s.\n").

**Defaults path** (`0x8100ac80`; the first-boot path, taken when the factory segment's body is empty): force-set every default in
table order (failure: "Could not set environment variable %s.\n"), then create the segment at `0xbfc04000`
with name `env`, version `v1.0` and the table's pool as the body, length 940. Success stores the segment
pointer; failure prints "Could not save environment variables in FLASH.\n". When the segment exists but is
empty, the sets run with the pointer set, and none of them writes because each equals its default; the
create then overwrites the empty segment.

### `env_set` (`0x8100a560`; arguments name, value, mode)

Empty means a null pointer or a first byte of zero. Modes: 0 normal; 1 force; 2 keep unknown.

1. An empty value for `passwd_key` or `netpasswd_key` in mode 0 does nothing and returns 0.
2. Scan the mirror table for the name (case-blind). On a hit: unless the mode is 1, a read-only row returns 2.
   A row with flag 2 parses the value into its word (zero for an empty value).
3. An empty value removes the name from the string table; otherwise the name is replaced (an existing
   entry keeps its spelling of the name) and the new entry is appended at the end.
4. Return the result of the save.

### `env_save` (`0x8100aa64`)

Does nothing (returns 0) when there is no segment. Asserts the segment's length less 0x40 is at least 940
("sizeof(evbuf) <= bodySize(flashSeg)", line 374). Looks the name up. When it is unknown and the mode is
not 2, returns 0; when it is known and the new value equals the looked-up one (string compare, case
sensitive), returns 0. Otherwise packs a 940-byte body from the table, in table order, keeping an entry
according to four conditions of the entry: A the mode is 2; B its name starts (case-blind, the length of
the set name) like the set name and the call is a delete; C its name is known (the lookup finds it); D it
is exactly the entry being set (the name matches and the next byte is `=`). With A as bit 0, B bit 1, C
bit 2 and D bit 3, the entry is kept for the combinations 4, 5, 9, 12 and 13. Consequences: known names
are always kept; an entry being deleted is dropped (and so is any entry whose name merely starts with the
deleted name); the entry being set is kept when known or in mode 2; entries of unknown names are dropped
unless they are the one being set in mode 2. Each kept string is copied with its terminator, followed by
an empty string. The bytes after it are not cleared in the stock code (stale stack); the rebuild clears
them. The body goes to the flash update routine with the segment pointer; a non-zero result prints "Error
updating environment variables in FLASH\n". The result is returned. "Known" means the lookup finds the
name in the segment body or the default table.

### `env_lookup` (`0x8100a928`)

Asserts the name is non-null ("evn", line 305). First the segment body, when a segment is set: each string
whose first (name length) bytes equal the name without regard to case and which has `=` next gives the
text after the `=`. Then the default table: a case-blind match of the name returns the row's default (or
the empty string). Else none. The stored body is consulted before the defaults, so a stored value wins.

### `getenv` and `env_entry_compare` (`0x81040850`, `0x810408b4`)

`getenv` is null when the table pointer is null. It walks the entry slots until the null and returns the
first non-null result of `env_entry_compare`. `env_entry_compare(name, entry)` compares upper-cased bytes.
When the name ends (a zero byte, or a `=`) at a position where the bytes so far matched, the answer is the
pointer after the entry byte at that position. When the bytes differ, the answer is the pointer after the
entry's `=` only if the name has ended and the entry byte just consumed is `=`; else none. So a name
matches an entry NAME=VALUE and gives the VALUE; a name that is a prefix of the entry's name does not.

### Other routines

`env_name_match` (`0x8100a854`) copies the name part of an entry (to a `=` or the end) to a buffer and
returns the pointer after the `=`, or none. Both arguments are asserted non-null ("str", "buf", lines 280
and 281). The module map calls it a compare; it is a split. `env_find_equals` (`0x8100a7e4`; not run here,
used by resetenv) returns the pointer after the first `=` and asserts non-null ("str", line 263); it scans
without a bound. `env_is_defined` (`0x8100aa38`) splits a name off an entry into a 64-byte buffer and
reports whether the lookup finds it. `setenv_normal` and `setenv_force` call `env_set` with modes 0 and 1.

Dead code (no caller and no pointer to it anywhere in the image; not rebuilt): `0x81040974` rebuilds the
string table from a list at the second table; `0x810409b4` copies its entries back; `0x81040a48` scans it for a
name; `0x81040ad0` is a return.

Assertion strings and the flash-update and create routines (`flash-write`) are outside this module. The
create routine is at `0x810394d0` (arguments: area, address, name, version, pool, length) and the update at
`0x810396f0` (area, segment, body). The module map names them `strlen` and `flash_write_fn_0396f0`.

## DS2502 ID chip and Ethernet address (established; replayed against the trace)

The chip sits on one wire. Two bits of the MACE ISA control word (`0xbf310008`, accessed as 64-bit loads
and stores): bit 2 drives the line (clearing it pulls the line low), bit 3 reads it. The same word holds
the two lamps (bits 5:4). Every access is a doubleword read-modify-write that keeps the other bits.

- **Low slot** (`0x81004fe0`, argument microseconds): read the word, write it with bit 2 cleared, delay,
  read the word, write it with bit 2 set. Four accesses around the delay.
- **Reset and presence** (`0x81005028`): low slot of 500 us, delay 15 us, then read the word up to 150
  times: stop at the first read with bit 3 clear (a presence pulse); after each read with bit 3 set,
  delay 1 us. After 150 reads with no answer, print "ds2502_init: presence pulse not detected\n" and fail.
  On success delay 1000 us and succeed.
- **Write bytes** (`0x810050b8`): each byte least significant bit first; a one is a low slot of 8 us then
  a delay of 60 us; a zero is a low slot of 90 us.
- **Read bytes** (`0x81005170`): the buffer is zeroed first. Each bit: low slot of 8 us, delay 1 us,
  one read of the word, the bit is bit 3, delay 100 us. Bits go in least significant first; the byte is
  stored after each bit.
- **CRC-8** (`0x8100354c`): the Dallas shift register (polynomial x^8 + x^5 + x^4 + 1, bits fed least
  significant first): shift right and, when the input bit differs from the register's low bit, xor `0x8c`.
- **Read ROM** (`0x81005280`): write 0x33; read one byte, which must be 9 (the family code); read six
  serial bytes (always six); read one CRC byte. The CRC over the family byte, the first n serial bytes (n is
  the argument) and the CRC byte must be zero.
- **Read memory** (`0x810053d4`, arguments buffer, n, address): zero the first n bytes of the buffer. The
  command bytes are 0xf0, the address's low byte and high byte; the CRC is computed over them; write
  them; read one byte, which must equal the CRC. Then read `128 - address` bytes, then one CRC byte; the
  first n bytes are copied to the buffer; the CRC over all the data bytes and the CRC byte must be zero.
- **Get address** (`0x81005674`): reset; read ROM (6); read memory (6 bytes, address 0); the six address bytes
  are the memory bytes in reverse order. Failures print "ds2502_get_eaddr: ds2502_read_rom failed!\n" or
  "ds2502_get_eaddr: ds2502_read_ram failed!\n" (a failed reset has printed its own message) and the
  address is ff:ff:ff:ff:ff:ff.
- **Text** (`0x81002d68`): `xx:xx:xx:xx:xx:xx` in lower-case hex into an 18-byte buffer; the terminator is not
  written (the buffer's last byte is zero from its initial value).

**Observed:** the stock boot runs the address read twice (once from `env_init`, once from the Ethernet
controller code), each a run of control-word accesses and delays of 1, 8, 100, 90, 60, 15, 500 and 1000 us. The model answered the board address
08:00:69:e1:02:a0. The stock presence loop read the word 13 times before the line dropped, so the read
count is timing-dependent; every other request is fixed.

## CPU clock (`0x81003208` to `0x81003450`, `0x81004ed8` to `0x81004fd8`, `0x81017e1c` to `0x81017e98`)

- **Measure** (`0x81004f40`; established, seen in the trace): write Count 0; then four runs of: write Count 0,
  write the CRIME timer (`0x14000038`, 64-bit) 0, read the timer (64-bit) and Count until the timer's low word is
  at least 23,496. Sum the final timer values and Count values; the result is the average Count; the average
  timer value goes to the output word.
- **Rate** (`0x81003208`): the count rate in Hz is `(66,666,500 / ticks) * count` in 32-bit arithmetic. The
  known-rate table (`0x81054e70`, 58 signed 32-bit values, 1,000,000 to 501,130,000 Hz) is searched for the
  entry nearest the rate (the first on a tie). When the rate is above the last entry by 3,999,745 or more it
  is returned unrounded; otherwise the nearest entry. Division by a zero tick count traps in the stock code.
- **cpufreq text** (`0x81003314`): twice the rate's whole megahertz (rate / 1,000,000, then doubled), printed
  with `%d` into the text at `0x81060010`, a four-byte field whose end touches the seconds counter.
  Returns the text's address. Observed: 180 for the model's R10000.
- **GetRelativeTime** (`0x81003360`; ARCS vector 21; not run): state words at `0x81060014` seconds, `0x81060018`
  residue, `0x8106001c` last Count, `0x81060020` rate. The first call measures the rate, stores Count and
  returns 0. Later calls add the Count elapsed (when Count has wrapped, one less than the wrapped difference)
  to the residue, and while the residue exceeds the rate subtract it and add a second. Returns the seconds.
- **MHz vector** (`0x81017e1c`; private vector 12; not run): the rate doubled (32-bit), divided by 1,000,000.
- Not rebuilt, no caller: `0x81004ed8` (a routine that sets bits in the ISA control word, and a loop timed on
  the CRIME timer) and `0x81017e50` (a tail that stores an index into four arrays).

## RTC power-request poll (`0x81002e7c` to `0x81002f60`, `0x81003130` to `0x81003208`)

- `0x81002e7c`: an empty routine, called once from the firmware-services initialiser.
- `0x81002e84`, the set-up: exactly the first-stage ISA reset, already rebuilt as `start::isa_setup`: byte
  read-modify-writes through the ISA window (register n at `0xbf3a0007 + 0x100 * n`): register A (`0x0a`) set
  bit 4 and bit 5 and clear bit 6; a bus sync (three doubleword reads: CRIME control, CRIME bank 0, the ISA
  control word); register `0x4b` clear bit 1; register `0x4b` set bits 7 and 0; register `0x4a` clear bits 1:0;
  register A clear bit 4; sync; set the word at `0x81054264` to 1. Verified against the trace, identical to `isa_setup` including that flag.
- `0x81003130`, the poll: does nothing while the flag is zero. Otherwise read register C (`0x0c`); when bit 7
  is clear, return (the common case: one byte read). When set: set register A bit 4 (selects the bank with the
  extended registers, **inferred** from the DS1685's layout), sync; read register `0x4a`, read it again, write it
  with bits 1:0 cleared; clear register A bit 4; sync; when bit 0 of the first read of `0x4a` was set, call
  power-off with 0. Bits 1:0 of `0x4a` are the kickstart and wake-up flags (**inferred**); the stock boot
  never takes the set path (**observed**: 31 polls, register C read 0x10 once, then 0).

## Verification

- The finder, `env_entry_compare`, `env_name_match`, `env_find_equals`, `env_lookup`, `hex_digit_char`,
  the CRC step and the rate rounding were run in the stock image under Unicorn on random inputs (compare,
  name split and find, lookups, CRC steps, rounding cases, and finder queries on random flash images with bad sums and names); the rebuild gave the same answer every time.
- `env_load_from_flash` followed by random `env_set` calls (modes 0, 1 and 2; empty values; the mirror
  and read-only names; cases of names) on random seeded segments, stock string table and save routine
  with the flash writers stubbed and recorded: the same return value, string table order, saved body and
  mirror words after every call (the rebuild's string table in that test is a list stand-in).
- The one-wire code was replayed against the stock trace (reads answered with the stock
  values): every read and every write value, in order. The delays' arguments come from reading the stock
  code; the stock delay-routine call count per run equals the rebuild's.
- Not verified: the whole of `env_init` against the stock string-table routines (only the stand-in), the
  defaults path and its creation call, the failure messages, `GetRelativeTime` and the power-off branch of the
  poll (no stock run reaches them).
