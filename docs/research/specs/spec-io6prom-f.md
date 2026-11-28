# IP27 base I/O PROM 6.156, work package f: the rest of the command monitor that needs no device (slice 6)

Written from the nested copy of the monitor in the 6.156 CPU PROM (the 741,486-byte ELF at `0xc000000011c00000`) and the stock request trace of a run that types menu option 3, enters the command monitor and types 21 commands. Offsets are from the load address; ratings are the six of QEMU's SGI manual pages as in [spec a](spec-io6prom-a.md). Nothing was read from a real machine or from IRIX source, and the names are ours.

The run (`ip27/baseio/slices.d/b6.env`) is its own, not slice 5's commands again. Menu option 3 (the monitor prints that diagnostics are not supported in this configuration and shows the menu again), then option 5, then `checksum`, `mcmp` and `mfind` over ranges of the monitor's own image, `ls` and `boot -f x` with no disk, `checkclk`, `dumpklcfg`, `serial`, `slvnvram`, `enable` and `disable` with no arguments (their usage text) and with a module, slot and processor, `enableall -y`, `setpart` answered `n` and `setpart -l`, `erasenvram -check`, `update`, `passwd` with `abc` twice, `resetpw` and `auto`. The slice ends at `Unable to boot; press any key to continue: `, 5,886,030 records and 2.46 billion instructions from the monitor's first instruction. It runs 661 functions, 78 of them past slice 5's 641 (32,348 bytes); with slice 5's the source covers 719 of 1,806 functions, 267,104 of 521,184 bytes of code.

What the model answers, which is evidence of the model and not of a machine: `ls` finds no `dksc(0,1,8)` or `dksc(0,1,0)`; `boot -f x` stops at the open; `checkclk` ends with `RSLT: FAIL`; `dumpklcfg` lists the one node (`IP27`, `MIDPLANE`, `BASEIO`); `erasenvram -check` reports a non-zero byte at offset `0xe` of the NVRAM; `update` writes two records; `passwd` stores and `resetpw` clears a password.

## Rust routines (`pk_n`)

| Address | Behaviour | Grade |
|---|---|---|
| 0x28378 | the doubleword at +8 minus the doubleword at +16 of its argument, as 32 bits; 1024 is added when that is negative (the distance between a head and a tail of a 1024-entry ring) | inferred |
| 0x38404 | stores 0 in a word of the monitor's globals | inferred |
| 0x6f708 | stores 1 in the same word | inferred |

The other 75 new functions are SGI's instruction sequences in `pk_m`, written by `tools/genpk.py`. Three leaf routines were tried in Rust and stay assembly because the Rust is over SGI's range: `0x513a0` (a node's register window, 12 bytes over), `0x6160c` (a byte of a table, 16 over) and `0x6f6cc` (a flag of a global record, 8 over).

## What the capture could not run

- `exit`, `single` and the menu options 2 and 4. `exit` and `single` restart the device walk (about five million records), and that walk reads and drops every byte typed ahead, so what follows is lost. Option 2 and 4 take an Esc as a cancel, but the plugin types the Esc with its return, and the install starts. They would need typing that waits for each prompt.
- `ping` waits for an address resolution that no network answers (a probe did not see it finish). `diag_scsi` and `diag_enet` were run once on a console and not captured (`diag_enet -h` reports failed stress loops on the model). `flashcpu` and `flashio` stop at the open of a file that does not exist; with a file they write a flash.
- `go`, `goto`, `reset`, `pod`: they leave the monitor.

## What the typing needs

The plugin answers the monitor's wait for a byte from a text ([spec e](spec-io6prom-e.md#the-console-input)), and stops answering when the trace reaches its record limit; the idle monitor then fills the limit, so a stall costs 12 to 60 million records (up to 8.7 GB of trace). Seven attempts stalled before this slice's capture ran to its end.

- The status load must not report a byte every time. With `dev type idle 1` the monitor's flush loops (after a key press, and when the device walk restarts) read the whole remaining text at once; with 3 they stop at the first return.
- The device walk that `exit`, `single` and `auto` after its key press restart reads and drops what was typed ahead, so nothing typed before it reaches the next menu.
- The menu's install screen (options 2 and 4) ends on an Esc, and an Esc typed with its return starts the install instead.
- Four attempts with a text of 1,100 to 1,130 bytes stopped being typed after 1,022 to 1,038 bytes. A text of 889 bytes was typed in full. The cause is open, and this slice's text is 441 bytes.

Set the record limit to a few times the run's expected length: this run is 5.9 million records.

Unverified: how a real UART's status bits behave while a byte arrives; the commands that write a flash, a disk or the NVRAM, which no capture runs (`update` and `passwd` write the model's NVRAM; what the real part stores is not checked); that `checkclk` fails on the model for a reason that holds on hardware.
