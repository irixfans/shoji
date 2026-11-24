# O2 PROM `firmware` segment (4.18): the environment monitor commands

Written from the shipped 4.18 `firmware` segment (flat image at `0x81000000`, sha256 `9cfc303d…`, cut from
the 4.18 installer image `11230c35…`) and from a Unicorn run of the stock routines
(`tests/record/env_commands_stock.py`, transcript `tests/env_commands_stock.txt`).
Addresses are run-time addresses. Grades follow the project's six ratings: **established** = read in the
instructions and reproduced by running the stock routine; **observed** = seen in a trace only;
**inferred** = what a register or name means; **not run** = read in the instructions, never executed in
the recorded dialogues. Trace and emulator results are model behaviour, not hardware.

The store the commands write is specified in [spec-fw-env.md](spec-fw-env.md) (`env_set`, `env_save`,
`env_lookup`, `getenv`). This page covers the command bodies that call it.

## The module

| Address | Routine | Grade |
|---|---|---|
| `0x8100aec8` | `resetenv` | established |
| `0x8100b0ec` | private vector 1: copies `min(length, 324)` bytes from the table at `0x810552f4` into its argument through `memmove` (`0x81040ae0`), returns 324 minus the copied count | established (calls and argument order), **not run**; **stub**, see below |
| `0x8100b138` | `setenv` | established |
| `0x8100b2c4` | `unsetenv` | established |
| `0x8100b350` | print one named variable (the helper `printenv` calls per name) | established |
| `0x8100b3b4` | `printenv` | established |
| `0x8100b4c4`, `0x8100b4f8` | assertions at `env.c` lines 843 and 853: each passes the text `0` and the file name to the assertion routine (`0x81003f5c`) | established (arguments), **not run** |

## Calls out of the module

All established from the call targets.

- `env_set(name, value, mode)` at `0x8100a560`; modes 0 normal, 1 forced, 2 keep unknown (spec-fw-env.md).
  `setenv_normal` (`0x81040810`) and `setenv_force` (`0x81040830`) are `env_set` in modes 0 and 1.
- `env_find_equals` (`0x8100a7e4`) and `env_name_match` (`0x8100a854`).
- The string table: `strtab_init` (`0x8103aa80`), `strtab_set` (`0x8103aa94`), the entry lookup
  `strtab_get_entry` (`0x8103ac18`).
- `memmove(src, dst, n)` (`0x81040ae0`): its first argument is the source. The assembly's overlap test
  compares the two pointers so that a copy from a lower address into a higher one runs backwards only when
  they overlap (established, from the instructions).
- `strcmp` (`0x81046c34`), `strcasecmp` (`0x81046014`), `strcpy` (`0x81046c90`), `printf_console` (`0x810442dc`).
- `select_console` (`0x81016d30`), `cpufreq_string` (`0x81003314`), `eaddr_to_string` (`0x81002d68`).
- ARCS: `Open` (`0x8100e900`), `device_ioctl` (`0x81016ebc`), `Close` (`0x8100f0b8`).
- `check_boot_variables` (`0x810172d8`, a later stage) and the flash writer `flash_update_segment` (`0x810396f0`,
  a later stage).

## `resetenv` (`0x8100aec8`)

1. Saves `passwd_key` and `netpasswd_key`, if the table holds them, into the frame: `passwd_key` into 48 bytes
   and `netpasswd_key` into 20. Each save adds to a count: 1 for passwd, 2 for netpasswd. The copy has no
   bound in the stock code (established); the rebuild stops at the buffer's end, which no recorded value reaches.
2. Calls `strtab_init` on the table. Then it zeroes the pool's unused tail, from table offset `0xc0` up to
   `0x468` (established from the store loop at `0x8100af70`). Bytes `0xbc` to `0xc0` are not zeroed (established, kept).
3. Force-sets each default in the table's order, skipping the rows with no default. Ten are set (AutoLoad,
   console, diskless, dbaud, volume, sgilogo, monitor, TimeZone, netaddr, crt_option). A failure prints
   `Could not set NVRAM variable NAME.` (established).
4. Puts the saved keys back with `strtab_set`: `netpasswd_key` first when the count is 2 or more, then
   `passwd_key` when the count is exactly 1 at that point (established). So the keys come last in the table,
   netpasswd_key before passwd_key.
5. Writes the flash body through the flash writer. The body is the string pool itself, 940 bytes from table
   offset `0xbc`, not a packed copy (established: the recorded body equals the pool). A failure prints
   `Error updating environment variables in FLASH`.
6. Only after the write: `select_console(0)`, then `cpufreq` is force-set from `cpufreq_string` when it is
   non-null, then `eaddr` is set from `eaddr_to_string` and forced. So neither appears in the flash body.
   (Established: the recorded body has no `cpufreq` or `eaddr`, and the table does after the call.)
7. Calls `check_boot_variables` and returns its result (established; the stock code leaves the callee's value
   in `v0`).

Recorded: one flash write per `resetenv`, and no flash write from the default loop. The default loop calls
`env_save` for each row, but `env_save` returns early because each new value equals the default the lookup
already gives (established from the trace, and from `env_save`'s equal-value rule in spec-fw-env.md).

On an empty store, `resetenv` leaves this table: `AutoLoad=Yes|console=g|diskless=0|dbaud=9600|volume=80|sgilogo=y|monitor=h|TimeZone=PST8PDT|netaddr=192.0.2.1|crt_option=1`,
then `cpufreq=180` and `eaddr=08:00:69:e1:02:a0` (the values the recorder's stubs return), and the flash body is
the first ten. With password keys set, they sit after crt_option, in the order netpasswd_key, passwd_key.

## `setenv` (`0x8100b138`)

The argument count picks the form:

- Four arguments, `setenv FLAG NAME VALUE`. The flag is compared with `strcmp` (case-sensitive):
  - `-f`: `env_set` mode 0. This is the normal mode, not a force. (Established: `setenv -f cpufreq 999`
    prints the read-only message, and mode 1 would have set it.)
  - `-p`: `env_set` mode 2, keep unknown names.
  - Any other flag: prints nothing and returns 1.
- Three arguments, `setenv NAME VALUE`: `env_set` mode 0.
- Any other count: returns 1 and prints nothing.

After `env_set` returns:

- 2 (read-only, not forced): prints `Environment variable "NAME" is informative only and cannot be changed.`
  and returns 0. The `dbaud` and `rbaud` steps below are skipped.
- Any other nonzero result: prints `Error writing "NAME" to the non-volatile RAM.` followed by
  `Variable "NAME" is not saved in the permanent environment.` (established). The save's own
  `Error updating environment variables in FLASH` comes first, from `env_save`.
- Then, whether or not the save failed (established from the flash-failure step): if the name is `dbaud`
  (case-blind), open `serial(0)` in mode 2. If it is `rbaud`, open `serial(1)`. When the open succeeds, call
  `device_ioctl(fd, 0x7404, 0)` and `Close(fd)`. The ioctl's third argument is 0, not the speed (established).
  A failed open prints nothing.
- Returns 0 once it has reached `env_set`.

## `unsetenv` (`0x8100b2c4`)

Argument count must be 2 (`unsetenv NAME`); otherwise it returns 1 and prints nothing. It calls
`setenv_normal(NAME, "")`, which deletes the name through `env_set` (established). A read-only name gives the
informative-only message. A save failure gives the same two messages as `setenv`. It returns 0 once it has
called `env_set`. A passwd_key delete is a no-op, because `env_set` returns 0 for an empty `passwd_key` in
mode 0 (spec-fw-env.md).

## `printenv` (`0x8100b3b4`)

**With no names**, it prints every variable in table order as `NAME=VALUE`. It skips `passwd_key` and
prints `netpasswd_key`. The name is split off each entry with `env_name_match` and compared with `strcmp`
against `passwd_key` only (established: the recorded `printenv (all)` prints `netpasswd_key=hush` and no
`passwd_key` line).

**With names**, it calls the per-name helper (`0x8100b350`) for each argument in order. The helper prints the
entry from `strtab_get_entry` as `NAME=VALUE`, and prints nothing for a name that is not set. It prints
nothing for `passwd_key` or `netpasswd_key` (established: both `printenv passwd_key` and
`printenv netpasswd_key` print nothing). The comparison is `strcmp`, so names are case-sensitive here; the
table lookup itself is case-blind.

`printenv` returns 0.

## Assertions and private vector 1

- The assertions at `0x8100b4c4` (line 843) and `0x8100b4f8` (line 853) load the text `0` (at `0x8104ac1c`
  and `0x8104ac28`) and the file name `env.c` (`0x8104ac20`, `0x8104ac2c`), then call the assertion routine
  with the line number. The recorder stubs the assertion routine: it records the three arguments and
  returns 0, so the transcript's return value is the stub's. Nothing in this image calls the assertions.
  The rebuild has them as `assert_env_843` and `assert_env_853` in `env_commands`.
- Private vector 1 (`0x8100b0ec`) stays a stub in `later.rs`. The SPB private vector entry 1 points at
  its stub, which stops the machine if a program calls it. Its copy source is a 324-byte table at
  `0x810552f4`: 27 twelve-byte entries, each a pointer into the stock rodata and a pointer just below the
  table (observed in the stock segment). This build's firmware ELF holds zeros at that address (observed),
  so a copy from it would not return the stock table. Carrying the table needs a decision on the data
  layout, which is not this module's.

## Strings

Message and name text, from the shipped firmware (established), at these run-time addresses:

| Address | Text |
|---|---|
| `0x8104aa50` | `passwd_key` (resetenv's name copy; the same string as `0x8104abec`) |
| `0x8104aa5c` | `netpasswd_key` |
| `0x8104aa88` | `Could not set NVRAM variable %s.\n` (shared with env-core) |
| `0x8104aac8` | `Error updating environment variables in FLASH\n` |
| `0x8104aaf8` | `cpufreq` |
| `0x8104ab00` | `eaddr` |
| `0x8104ab08` | `Environment variable "%s" is informative only and cannot be changed.\n` |
| `0x8104ab50` | `Error writing "%s" to the non-volatile RAM.\nVariable "%s" is not saved in the permanent environment.\n` |
| `0x8104abb8` | `-f` |
| `0x8104abbc` | `-p` |
| `0x8104abc0` | `dbaud` |
| `0x8104abc8` | `serial(0)` |
| `0x8104abd4` | `rbaud` |
| `0x8104abdc` | `serial(1)` |
| `0x8104abe8` | empty string (the value `unsetenv` passes) |
| `0x8104ac08` | `%s\n` (printenv) |
| `0x8104ac20` | `env.c` |

The store is the string table specified in spec-fw-env.md (`0x81072438`, 1136 bytes; pool at `0xbc`, 940 bytes).

## Recorded dialogues

`tests/env_commands_stock.txt` holds 29 steps the recorder ran: resetenv, setenv with and without flags (including
`-x`, argc 2 and argc 5), dbaud and rbaud with an open that fails, a read-only name, a flash write that fails,
printenv in its forms, unsetenv with and without a flash failure, the password keys kept across resetenv, and
the `-f` and `-p` flags on a read-only name, and the two assertions. The Rust module replays the same steps and must match the
transcript line for line (`env_commands::tests::the_dialogues_match_the_stock_routines`).
