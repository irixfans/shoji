# eeprom

The Indy's CPU-configuration EEPROM, a 93C56-class serial part behind the MC's EEROM register (MC
offset `0x30`). `read_word` clocks out one 16-bit word a bit at a time, waiting 200 Count ticks per
clock edge. Word 17 holds the board's secondary cache size in 4 KiB pages. 0 means none.

## Hardware

The Indy (IP24) CPU board. The Indy HAL reads word 17 for its secondary cache size
([`ip22/hal/src/cache.rs`](../../ip22/hal/src/cache.rs)). The ARC stage does not read it; see the
[devarc README](../../devarc/README.md). The Indigo2 is not checked here.

## Sources

The read protocol and the meaning of word 17 come from the Linux `ip22-nvram.c` driver. The code
comment cites it as a software expectation. We have not checked the timing against a datasheet.

The same part holds the CPU's byte-order mode bits. The [windy design](../../docs/designs/windy-nt-platform.md)
section 7.2 says the PROM toggles two of them. This crate does not read or write those bits.

## Build and test

`tools/build host-tests`. The read is tested in `crates/ip22hw` (`tests_eeprom.rs`) on the recorder.
Notebook: [shared, 2026-11-24](../../docs/notebooks/shared.md#2026-11-24).
