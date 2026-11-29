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
- `model` (feature `model`, and in tests): the part as a state machine with power-loss faults, and `LeCpuWindow`, QEMU's big-endian flash device as a little-endian CPU sees it (a store that does not carry a word after the reversal is refused with no cycle). `mips` (tests): an interpreter that runs the block, and a 64-bit one that runs the IP35 stub against the flash's boot space.

## Build and test

`tools/build host-tests`, or `cargo test -p nodeflash`. The sweeps cut power at the edges of every phase and at one cycle in 509 elsewhere. The sweep over `switch_to_irix` powers the part back on after each cut and boots what is left: NT before the erase, IRIX after the last programmed unit, neither inside the window ([D-0032](../../docs/decisions/D-0032-flash-erase-safety.md)). It runs twice, once straight (the big-endian shim) and once through `Little` over `LeCpuWindow` (the stage), and a third test shows both issue the same cycles. The byte reversal is QEMU's reading of the window for a little-endian CPU; the hardware's is unknown (approximation).
