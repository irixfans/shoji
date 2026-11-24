# O2 PROM `firmware` segment (4.18): the MACE Ethernet driver

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`), from the stock request trace of it on
QEMU's `o2` (R10000 offering, console=d and console=g, AutoLoad=No) up to the first `Option? `, and from stock routines run
under Unicorn. Addresses are run-time addresses. Grades: **established** = read in the instructions and either seen in the
trace or reproduced by running the stock routine under an emulator against recorded inputs; **observed** = seen in the trace
only; **inferred** = what a register, value or name means; **not run** = read in the instructions, never executed by the
stock boot. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{mace_ec,mace_ec_regs}.rs`; the replay is the test in `mace_ec.rs` over
`tests/mace_ec_stock.txt`, recorded by `tests/record/mace_ec_stock.py`. The routines span `0x810074f0` to `0x81009560`,
27 of them.

## Who calls what (established, by call sites and the trace)

The installer table (`0x81054280`, 12-byte records) has the driver's installer, `0x81009248`, as its third record, tag 1
(under the root), after the CPU/cache/memory installer and the display installer and before the serial one. The boot runs
that installer, the two helpers it uses for the controller (`0x81009028`, `0x81009074`), the PHY probe, the MDIO read, the
PHY-name routine, the peripheral-data routine and the driver's init (`0x81008fac`).

The installer gives the peripheral node a key: the network stack's driver entry (`0x81020c9c`), which runs this module's
init when its request word is 0 (observed, as the boot runs it). Every other routine here (open, close, the transmit and
receive paths, the poll, the output and ioctl entries, the self-test) is reached only through the interface structure's
function words or the stack's dispatch, none of which the boot to the first prompt exercises.

## Controller registers (established for the accesses the boot makes; names and the rest inferred from use)

Block at `0xbf280000` (physical `0x1f280000`), doubleword registers of which the driver uses the low word at `+4` and
the halfwords inside it.

| Offset | Use |
|---|---|
| `+0x04` | MAC control: bit 0 reset; bits 31:29 chip revision; the driver ORs in link mode bits (8 = 100 Mb, 2 = full duplex) |
| `+0x14` | DMA control: `0x9002` enables both rings, `0x8000` is the receive enable cleared on the last close |
| `+0x34`, `+0x36` | transmit read pointer (controller's) and write pointer (driver's), halfwords |
| `+0x45`, `+0x46` | bytes: receive FIFO fill count, FIFO level (read by the self-test) |
| `+0x64`, `+0x6c`, `+0x74` | PHY data (bit 16 busy), PHY address, PHY go |
| `+0xa0`, `+0xa8`, `+0xb0`, `+0xb8` | station address, multicast filter, transmit ring base, transmit FIFO physical address (doublewords) |
| `+0x104` | receive FIFO: a store hands over one buffer's physical address |

## MDIO and the PHY probe (established, trace and replay)

A PHY register read stores `(phy_address << 5) | reg` to the address register, `reg` to the go register, waits 25 us, and
polls the data register every 25 us while bit 16 is set; the answer is the last data word. A write stores the same address
word, then the value to the data register, and polls the same way (it returns the last data word like a read). A modify
reads, merges under a mask and writes. The PHY address lives in a byte (`0x810551e0`, `0xff` while none is known), and is
sign-extended when it goes into the address word.

The probe (`0x810076a0`) returns the cached identifier at once when the address byte is below 32. Otherwise it tries
addresses 0 to 31: reads registers 2 and 3, forms `(r2 << 12) | (r3 >> 4)` and, at debug level 3 or more, prints both
registers. The DP83840 identifier gets bit `0x20` set in its register `0x17` before the test. A hit stores the identifier
and the low four bits of register 3 as the revision, names the part (below) and returns the identifier; 32 misses leave the
address at `0xff` and return -1. Known identifiers: ICS1889 `0x15f41`, ICS1890 `0x15f42`, ICS1892 `0x15f43`, QS6612X
`0x181440`, DP83840 `0x20005c0`. **Observed** on the model: addresses 0 to 7 answer all ones; address 8 answers `0x0015`
and `0xf423`, which is an ICS1890 revision 3.

Naming: a known part gets its name with the revision written as a hex digit over the name's last character
(`ICS1890-3`), stored as the peripheral's identifier with its length. An unknown part is formatted into an 8-byte buffer
whose format string sits right behind it, so the 10-byte result overwrites the format's first two characters (established
by the replay).

## Link set-up (`0x81007834`; established by replay of 20 scenarios, not run in the boot)

Run after the probe when the controller comes up. If the `ec0mode` variable is set: its first letter `t` or `T` gives full
duplex with the standard loopback bit also set in register 0 (`0x4100`; loopback inferred from the bit's usual meaning),
`f` or `F` full duplex (`0x100`); a 1 as the first character with a 0 as the third (as in `100`), or a 1 as the second with a
0 as the fourth (as in `f100`), adds the 100 Mb bit (`0x2000`); register 0 is written with the result. With no variable and a MAC
revision of 0 it forces 100 Mb full duplex (`0x2100`). Otherwise it starts auto-negotiation (`0x1000`), waits 100 ms, and
polls the status register's done bit (`0x20`) across at most 30 further waits of 100 ms. Then, if register 6 does not say
the partner can negotiate, the mode comes from the part's own status register (ICS: `0x11`, `0x8000` 100 Mb, `0x4000` full;
QS6612X: `0x1f`, `0x8` and `0x10`; DP83840: `0x19`, 100 Mb when bit `0x40` is clear, never full), and any other part uses what the two ends advertise (as does every part when the
partner can negotiate), strongest first: 100BASE-T4 (counted as plain 100 Mb), 100 full, 100 half, 10 full, else
half duplex at 10 Mb. After any branch it waits 100 ms, reads the status register and waits again. The result is the
MAC mode word (8 and 2 bits). Debug text at debug level 1 or more names each step.

## Installer, tree nodes (established, trace)

Prints `ec0: mace_ec_install(0x%x)` at debug level 1 or more. Writes 0 to MAC control, probes, writes 1 back. The observed
run makes 59 requests to the block in all: the control write, 54 for the probe through address 8, the control write of 1, the
revision read, and init's two reset writes. Reads the MAC revision
from bits 31:29 of `+4`, and writes it as a hex digit at the end of the controller's identifier
(`110Base-TX revision N`); stock takes the digit **one place past** the revision in its digit table, so revision 1
prints as 2 (replay). Builds the 0x4c-byte configuration data (halfwords 1 and 10, text pointers "net", "SGI-MH",
"MACE-EC", a zero word, "Ethernet" at `+0x14`, MTU `0x5dc` at `+0x24`, address length 6, the station address from the
ID chip at `+0x2c`, zeros after), adds the controller (class 5, type `0x14`, version 1, revision 10, affinity 1) under the
caller's node, and when the probe found a part (identifier above zero) adds the peripheral (class 6, type `0x25`, flags
`0x60`) under it and sets its key to the dispatch entry. A null node from either add fails an assertion with line
`0x437` or `0x43f` of `mace_ec.c` and carries on.

## Init, reset (established)

Init (`0x81008fac`) prints `ec0: mace_ec_init()` at debug level 1 or more, points the module at its 0xe8-byte interface
structure (`0x81060100`), clears it, stores the register base and resets: DMA control 0, MAC control 1. Returns 0. The
unit routine (`0x81009010`) answers 1 for unit 0 and -1 otherwise.

## Controller bring-up (`0x81007c2c`; established by replay)

Reset, then MAC control ANDed with `0xffffff90` and ORed with `0x20 | 0x054a9500`, probe; -1 with a reset when no PHY. Sets the link up, ORs the mode into MAC control, and reads the status register: no link bit prints "no
carrier" and resets, -1. A transmit FIFO tile comes from the DMA tile pool when the interface has none (null: -1), is
zeroed, and its physical address (low 29 bits) goes to `+0xb8`. The station address comes from the ID chip, written to
`+0xa0` (the doubleword with the two pad bytes in front); the filter and ring base are zeroed. A group bit (bit 0) in the
address's first byte prints "invalid ethernet station address", resets and returns -1. When the receive pool is not set,
a tile is taken (null: -1), zeroed and split: four chunks of `0x4000`, each with four 2 KiB receive buffers at 4 KiB
steps and four transmit buffers at 2 KiB past them. Every receive buffer is cleared and handed to the receive FIFO, the
ring positions are zeroed, and DMA control gets `0x9002` ORed in. Returns 0.

## Rings, transmit and receive (established by replay, not run in the boot)

The transmit ring has 64 descriptors of 128 bytes in the FIFO tile; 16 buffers bound the frames pending. A descriptor's
first doubleword is the command, the second the pointer word, and short frames sit inline at the end of the entry.

- `tx_reap` (`0x8100803c`): with nothing pending it brings the controller up again when its write and read pointers
  differ, and returns 0. Otherwise it looks at the oldest descriptor's status: without the done bit (bit 63) it brings the
  controller up again once six seconds have passed since the last transmit, and returns 0. Done: prints the status at level 2,
  and when bit 23 (set for a clean send) is clear prints the error text (the length and the names of the set flags among
  giant, underrun, excess collisions, excess deferral and late collision, joined with commas, all only when the verbose flag
  is set), stamps the time, writes `0x7e0001` back to free the slot, advances, and asserts the pending count stays
  non-negative. Returns 1.
- `tx_queue` (`0x810083a8`): a full ring frees the packet and returns -1. A packet under `0x78` bytes is copied inline
  (padded to 60), the command being `(start << 16) | (padded length - 1)`; a longer one keeps its 14-byte header inline and the
  rest in a transmit buffer, the second word holding the payload length less one and the buffer's physical address. Prints the command at level 2,
  syncs, frees the packet, stamps the time when the ring was idle, advances, checks the pending count and writes the new
  write pointer until the controller's register reads it back.
- `ec_output` (`0x81008658`, the interface's output entry): a destination of family 0 holds a ready header (destination
  address and type taken from it); family 2 resolves the IP address through the network stack's ARP routine and uses type
  `0x800`; anything else frees the packet and returns -1. It puts a 14-byte header in front of the data (asserting there is
  room, with line `0x296`), and hands it to `tx_queue`.
- `ec_control` (`0x810087d0`): prints at debug level 1 or more; command `0x6e02` resets the controller and returns 0; any
  other command stores 7 in the block's status and returns 7.
- `rx_reap` (`0x810088ec`): takes the next of the 16 receive buffers; no done bit returns 0. The frame length is clamped to
  `0x40..0x600` and loses the 4 CRC bytes. A frame without the error bit is copied into a new network buffer (offset 2)
  and handed on by type (`0x800` to the IP input, `0x806` to ARP, others freed); an erroneous one prints its length and flag
  names (symbol, dribble, CRC, preamble, giant, carrier) when verbose. The buffer is cleared and returned to the receive
  FIFO either way, the index wraps at 32, and 1 is returned.
- `ec_poll` (`0x81008cd4`): once at a time, runs `tx_reap` to exhaustion and then `rx_reap`.

## Open and close (established by replay, not run in the boot)

Open (`0x81008d4c`) prints at debug level 1 or more, marks the caller's private block and points it at the interface. If
the interface already has an up flag it only counts the open. Otherwise it reads the station address from the ID chip,
asserts its first byte is 8, brings the controller up (failure stores status 8 and returns 8), and fills in unit 0, MTU
`0x5dc`, the three entries and flags `0x43`. Close (`0x81008ea0`) counts down; the last one clears the receive enable, waits
up to six seconds polling for the transmit ring to drain, resets, clears the up flags and prints at debug level 1 or more.

## Self-test (`0x81009330`, `0x810094c8`; established by replay, not run)

The test routine prints at debug level 1 or more, writes 0 to MAC control, runs the three stages and the probe, and writes 1
back; the result has 2 added when the receive FIFO test fails and 4 when the PHY probe fails (1 and 8 stand for the empty
first and last stages). The first and last stages (`0x81009328`, `0x810094c0`)
are empty in stock and return 0. The FIFO test pushes 16 values (`(0x17 * i) ^ 0x55555`, shifted left 12) and checks the
fill count after each, then reads them back four at a time against the level byte, and requires the level to end at 16.
A different pattern is expected on the way out than went in; the replay shows it (8 bad-word scenarios).

## Grades and what was run

- **Request trace (console=d, console=g and the R5000 offering)**: the rebuilt segment with this module in place makes requests
  identical to stock's on QEMU's `o2` (537,939 for console=d, 618,533 for console=g, 230,850 on the R5000 offering to the first
  `Option? `), with identical RAM stores for console=d and the R5000 offering, identical console text and an identical
  graphics screendump for console=g. The skip windows of the Ethernet installer, probe and init are gone, with the one-wire
  delay that ends the installer now ours; the Adaptec attach stretch, whose bridge accesses belong to the SCSI driver, is
  still skipped. The installer, the 59-request probe, init and reset are
  established by this comparison.
- **Unicorn replay**: 123 cases in `tests/mace_ec_stock.txt` run the stock routines on the stock segment with the chip's
  registers, ring memory, time, tile pool, allocator, tree add and ID chip answered from a script, and the library
  routines (delay, print, assert, free, ARP and IP input) replaced by logging stubs. The Rust runs the same inputs; the
  requests in order, return value, interface structure, variables and watched memory are compared. A changed timeout
  constant makes it fail.
- Not run: the transmit and receive paths against a real or modelled controller; the self-test on the model; the network
  stack's end of the interface; PROM 4.8.
