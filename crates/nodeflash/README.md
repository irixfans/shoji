# nodeflash

Erase and program the boot flash of an Origin node (IP27 and IP35), set the R10000 mode word, and lay the dual-order
boot block the [chain loader](../../docs/designs/chain-load.md) needs. Written for the big-endian shim that runs under
SGI's stock PROM, and run on the host against a model of the part.

## Hardware and sources

| Part | Fact | Rating |
|---|---|---|
| IP27 node flash, 1 MiB, 16 sectors of 64 KiB, code in sectors 0 to 13, log in 14 and 15 | the sizes: PROM Technical Reference 108-0170-001 p. 2-3 | established |
| AMD command set: reset `0xf0`; unlock `0xaa`/`0x55` at `0x5555`/`0x2aaa`; `0x90` autoselect, `0xa0` program, `0x80` erase with a second unlock and `0x30` at the sector; done when a read returns the data | read from the shipped 6.156 PROM (`0x1fc0a4ec`, `0x1fc0a888`, `0x1fc09ec8`, `0x1fc0a6dc`) | software expectation (shipped code), not a data sheet |
| IP35 position: 16-bit parts, unlock `0x555`/`0x2aa`, 128 sectors of 64 KiB per 8 MiB | read from 6.210 (`0x1fc12fc8`, `0x1fc128a8`, `0x1fc132b8`); sector count is QEMU's model, the patent says two 8 MB parts | software expectation; geometry inferred |
| Writes go through the boot window one byte per doubleword slot (IP27), reads one to one | PROM 6.156 `fn_0a6dc` and `fn_2ac3c`; US 6,751,698 for the IP35 window | software expectation, established |
| The accepted identifiers `(0x01,0xd5)`, `(0x01,0xad)`, `(0x01,0x22da)` | the probe at `0x1fc0a888` | software expectation. The fitted part's number is unknown |
| The byte sum of the payload (`0xdddd0` bytes on 6.156) is a multiple of 256 and the record's adjust word absorbs a change | spec-ip27prom-c2; chips `platforms/ip27/dual-boot.md` | observed (stock image), software expectation (rule) |
| Whether a little-endian CPU reads a flash word, a swapped pair or the bytes | unknown: chips `platforms/ip35/dual-boot.md` section 2 | unknown, so the block is built for a named reading (`Lane`) |

No flash data sheet is held. The driver is the sequences the PROM uses, which is what the fitted part has to accept.

## What is in it

- `driver`: reset, autoselect, program, sector erase, verify and sector rewrite over a `Bus` trait. A program that needs a
  0 turned into a 1 is refused. A rewrite erases only when it must.
  `Window` and `Little` are the IP35 boot window as a little-endian CPU drives it (a doubleword store at eight times the unit address, a halfword read at twice it, both byte-reversed): the ARC stage's way back to IRIX runs `switch_to_irix` through them.
- `image`: the configuration record, mode word bit 15, the byte sum and the credit that lets a commit clear bit 15 with no erase.
- `bootblock`: the template for the first words and the little-endian stub, for each lane reading, and the Origin 300's stub (`ip35_stub_words`, the byte reading only), which restores the Bedrock's memory configuration and copies the record and layer from the flash tail to RAM.
- `install`: `stage`, `install` (and `install_with_stub`, which puts the stub into the same rewrite of sector 0 over unused vector-table slots, as the IP35 layout needs, and first programs the 64 KiB copy of the stock sector 0 into the tail where the layout has room), `commit`, `switch_to_irix` (the NT to IRIX rewrite that keeps the block, built from that copy), `stock_copy` and `restore`, with the safety checks.
- `install::full` (`reflash`, `commit_image`, `restore_all`, `armed_image`): the whole code area (14 sectors of 64 KiB on the IP27, 32 on the IP35) written from an image the caller supplies, for the dual-order firmware that replaces SGI's payload. `reflash` hands the caller the current area to save before the first erase, keeps the board's own configuration record (mode word, clocks) in place of the image's, writes the other sectors first and sector 0 last, and erases a sector only when it must. It leaves bit 15 set with the credit armed; `commit_image` then clears it with no erase, as `commit` does. `reflash_commit` is the two in one call, for an image that cannot be reset into half-written. `restore_all` writes the saved area back from any state an interrupted reflash left ([D-0032](../../docs/decisions/D-0032-flash-erase-safety.md)).
- `log`: NT's boot-variable log (arcfw `flashlog`) on a layout's sector pair (`Layout::log`), through the same `Bus`: `open` identifies the part as the stock PROM does, then reads, programs and erases it a byte at a time. The IP35 pair is the last two 64 KiB sectors of position 0 (inferred: past the 2 MiB code area, away from position 1's PROM variables; the fitted part's sector map is unknown). The IP27 has none: sectors 14 and 15 are SGI's own variable log and 0 to 13 hold the payload, so `open` refuses until a layout frees a pair (FW-X03).
- `model` (feature `model`, and in tests): the part as a state machine with power-loss faults, and `LeCpuWindow`, QEMU's big-endian flash device as a little-endian CPU sees it (a store that does not carry a word after the reversal is refused with no cycle). `mips` (tests): an interpreter that runs the block, and a 64-bit one that runs the IP35 stub against the flash's boot space.

## Build and test

`tools/build host-tests`, or `cargo test -p nodeflash`. The sweeps cut power at the edges of every phase and at one cycle in 509 elsewhere. The sweep over `switch_to_irix` powers the part back on after each cut and boots what is left: NT before the erase, IRIX after the last programmed unit, neither inside the window ([D-0032](../../docs/decisions/D-0032-flash-erase-safety.md)). The sweep over `reflash` cuts power at the same places and shows sector 0 stays SGI's until its own rewrite starts and that `restore_all` puts the stock flash back from every cut; it runs on a part with 1 KiB sectors, and the 64 KiB geometries run once through. The switch sweep runs twice, once straight (the big-endian shim) and once through `Little` over `LeCpuWindow` (the stage), and a third test shows both issue the same cycles. The byte reversal is QEMU's reading of the window for a little-endian CPU; the hardware's is unknown (approximation).
