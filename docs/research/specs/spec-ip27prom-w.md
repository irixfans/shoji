# IP27 CPU PROM 6.156, work package w: the KLCONFIG component builders, the PCI device probe and the IOC3 serial DMA diagnostic

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the stock request trace on QEMU's `origin200` with one
processor, reset to the DONE after `Discovering local IO` (9,500,473 records) and on to the DONE after `Discovering NUMAlink connectivity`
(18,549,569). Grades: **established** = read in the instructions and seen in the trace; **observed** = the function ran and its calls and
device requests are in the trace, but its stores to RAM are not (the trace of these slices has no RAM stores); **inferred** = read in the
instructions only (a path the stock run never takes, or a name taken from a message); **unknown**. Trace results are model behaviour, not
hardware. Addresses are flash offsets; the code runs through the mapped window. The strings the routines name are in SGI's image, in the
three pools the global-pointer table holds (messages at flash `0x6dfe8`, formats at `0x65fe8`, variable names at `0x5dfe8`).

The component records are the node's KLCONFIG: each is a block from the node's heap (`0x41d20`, 192 bytes) whose first bytes are the kind (1 CPU,
2 hub, 3 memory bank, 5 Bridge), a presence byte at +2, the owning node (halfword at +34) and a link word at +28 that these builders set to -1.

## The component builders

| Address | Behaviour | Grade |
|---|---|---|
| 0x456c4 | `(nasid, rec)`: fills the CPU record's clock and cache fields from the boot-flash header of the node (`0x9000000030000000` plus node, the doubleword at +112 is the clock in hertz, the word at +100 the CPU mode word): the clock in MHz at +60, the cache field bits of the mode word at +58 (bit 15 of it is stale stack, as SGI's), a one-hot size at +62, twice the clock divided by the field in bits 21:19 plus one at +64. On the node it runs on (`0x5ac1c`) the revision (`0x3f58`) goes to +56, and when its high byte is 15 and the cache field allows it the clock is halved into +64; for another node +56 is 0x0900 below 251 MHz and 0x0e00 above. Sets +1 to 2 | observed |
| 0x459ec | `(nasid, out, name)`: gives -1 unless the node's board text (`name`, or the text `0x39f6c` reads from the Hub register at +0xa8 of the memory block) contains the board name `IP31` and the nibble at bits 7:4 of the Hub register at +72 of `0x1a20000` is not 15; stores the nibble at `out` when `out` is set. A second read of the register is made only then | observed |
| 0x45ad8 | `(base, node, slot)`: the memory-bank record of the node: allocates (`0x41d20`), stores kind 3, the node and slot, whether the PROM variable `DisableMemMask` exists (0xfe, else 0) at +4, the eight bank sizes (4 shifted left by each 3-bit field of `0x46a90` of the memory configuration at `base + 0x200018`, 0 for a zero field) at +60 and their sum at +56, the field at bits 33:32 at +58, bit 28 as 0x100 in +76 or-ed with the hex value of the variable `Premium` (default `00`). Then reserves a 32-byte block (`0x41b8c`) and stores its offset at +48. Allocation failures print the node and stop | observed |
| 0x45d04 | `(base, node)`: the hub record: kind 2, whether the node is the one the processor runs on at +2, the board nibble of `base + 0x600000` at +3, the board text copied (`0x39f6c`, length `0x54e20`, space `0x40510`, copy `0x4cf50`) into the node's RAM, the doubleword at +120 of the boot-flash header at +88, a 792-byte block at +48 and a 192-byte block whose offset is stored at +788 of the first. Failures print the node and stop | observed |
| 0x45f18 | `(base, node, b, fill)`: the record of processor `b` (0 or 1): kind 1, present when the Hub's processor block at `0x180000` plus 0x50 (A) or 0x58 (B) is non-zero. An absent processor is named by the variable `DisableA` or `DisableB` (`0x58b60`; value text before a `:` is parsed into +4, absent colon gives 253, presence sets +2 to 2) or else by the revision the Hub's identity register at +0x108 or +0x110 gives (`0x39f9c`, `0x39f94`, `0x55220`), whose short name is formatted (`0x581b4`) into a line `0x55220` receives (flag 1 for revision 180). Then +24 gets `b`; with `fill` the clock fields (`0x456c4`), otherwise 0xffff at +60 and +56; a 64-byte block at +48 | observed |
| 0x40594 | `(bridge, node, slot)`: the Bridge record of the widget at `bridge`: kind 5, the node's doubleword at +24 copied to +16, the slot at +24, the widget number (bits 31:24) at +32, 255 at +56 and 7 at +57, the ID word's part (bits 27:12) at +10 and revision (bits 31:28) at +3, a 104-byte block at +48. Gives the record or 0 | observed |
| 0x40e84 | `(node, bridge, flags, name, text, out)`: describes a widget: prints and gives 0 when `bridge` or `node` is zero; reads the ID word; with a board text that has `Laser:` parses the hex number after it into the node's +24; copies `text` to `node + 153`; builds the Bridge record (`0x40594`, the slot gets 16 more for an XBridge or PIC of manufacturer 36); copies `name` into the node's RAM; stores the record at `*out`; gives 1 when bit 5 of the widget's status word (+12) is set, otherwise 0 (printing when `flags` bit 0) | observed |
| 0x43274 | `(bridge, flags)`: asks the board text (`0x41990`, `0x41538`) what kind of board the widget is and builds its record: kind 0x21 (`0x41410`, with the flag byte or-ed into +9), 0x22 (`0x412e8`), 0x23 (`0x411c0`) or any other kind (`0x41094`); describes it (`0x40e84`); for an XBridge or PIC of manufacturer 36 describes the second half (+0x800000) too; except for kind 0x74 probes the PCI devices (`0x406bc`) of each half. Gives the record, or 0 when a description fails | observed |

## The PCI device probe (0x406bc)

`(bridge, rec, flags, table)`: for slot 0 to 7 of the Bridge, `0x40368` fetches the device's ID word; for an absent device nothing is done. Otherwise
the slot's resource word (`0x402e8`) and ID word go to `table + 8 * slot` (ID at +0, resource at +4), `0x40264` says whether the device has a second
function, and each function (`flags` bit 0 prints a line per function) is dispatched on the ID word as the 32-bit value it was read in:

| ID word | What | Grade |
|---|---|---|
| 0x510a9 | `0x41efc` with kind 22 | inferred |
| 0x210a9 | `0x41efc` with kind 0 and the probe flag; the record's byte +3 is incremented | inferred |
| 0x310a9 (the IOC3) | works out the device's window and configuration address from the slot and function; for kind 0x21 boards that have bit 7 set in +9 or for slots below 3, and for kind 0x7x boards, a first-time Ethernet and console set-up (`0x3ff10`, then the serial DMA diagnostic `0x3f900` and `0x3f7cc`, `0x3f4e4` once under a flash flag) unless slots are 5 and up; then `0x3f6b8`, `0x3f410`, and the record `0x3f1a8` whose +4 gets the diagnostic's result | observed |
| 0x10e3, others | `0x41efc` with kind 0 (a line is printed for unknown IDs) | observed |
| 0x10201077 (QLogic) | `0x3eebc` and `0x3ed94` with kind 11 | inferred |
| 0x93d3d (3Dlabs) | the first time only (a flag word in the PROM's data): `0x3eebc` and `0x41efc` with kind 7 | inferred |
| 0x11609004 (Adaptec) | `0x41efc` with kind 25 | inferred |

After every record made, +36's bit 11 takes bit 0 of the second-function answer and bits 10:8 the function number. The routine is the largest of the package and
is two pieces in the flash tail (`.text.ovf.fn_406bc` and `.text.ovf.fn_406bc.dev`, which holds the dispatch for one function).

## The IOC3 serial DMA diagnostic (0x3f900)

`(flags, bridge, dev)`: mode in the low nibble of `flags` (2: return 0 first; 3: verbose and keep going; 4: no loopback), 0x01 prints a banner, 0x10 verbose, 0x20 keep going,
0x40 sets up the first port too. Arms the fault catcher (`0x5aee4`; a fault prints the exception text and gives 85) and runs `0x3e9ac`, finds the
IOC3 base (`0x3e918`; 0 prints and gives 52), zeroes a 4 KB page of RAM, fills two 2 KB halves with the letter pattern (`0x3e87c`), sets
the IOC3's serial-DMA registers (words at +40, +44, +52, +60, +184, +188, +208, +212, +216, +236 and the UART bytes at `+0x20000` plus 0x170 to 0x17f), starts both
channels in loopback (the modem-control byte's bit 4, cleared for mode 4) and polls the last doubleword of each half until its four bytes have bit 7
set (100 microseconds between tries, up to 50,000), then clears loopback, prints a timeout line per channel that did not finish and checks the patterns
(`0x3e4d8`): 75 for the first half, 0x4c or-ed in for the second. Observed: the stock run takes this path for the IOC3 at widget 8, and reaches it once.

## The three discovery wrappers

| Address | Behaviour | Grade |
|---|---|---|
| 0x50ad4 | `(node, flags)`: reads the widget ID at the node's local I/O window (`0x9200000000000004` plus node) under the fault catcher and builds the component by part: 0xc002 or 0xd002 the Bridge (`0x43274` at widget 8), 0xc003 or 0xc013 `0x4291c`, 0xc102 `0x42b64`, 0 or 0xd000 or 0xd100 `0x42d2c`, 0xc101 nothing; the record gets the node's halfword +14, byte +16 and its own address at +136. An unknown part prints and gives 0, a fault prints the cause and gives 0. Prints the `Discovering local IO` heading unless `flags` bit 8 says it is printed, and `DONE` after | observed |
| 0x50d6c | `(base, node)`: the midplane board record: kind 'A', name byte '0'; the board's module text is read from the node's RAM: the serial after `Serial:` up to a `;` (ten characters at most, and then no terminator, as SGI's) goes to `0x41df4` with the new component's name field, the part number after `Laser:` to +24. Files the record (`0x458ec`). A serial of ten characters or more makes `0x41df4` read past SGI's buffer into its stack; the rebuild does not copy those bytes | observed, inferred for the long serial |
| 0x50ff8 | `(base)`: the node board: kind 17, level 3 at +6, the board nibble at +7, the name byte at +10 (`0x461fc` of a register at `base + 0x220048` when the PROM's global flag is zero), the two CPUs (`0x45f18`), the hub (`0x45d04`) and memory (`0x45ad8`) components, and the text `IP31` (or `IP27` when `0x459ec` says the board is not an IP31) at +153. Files the record | observed |

## Differences from SGI's code, declared

- The rebuild's stack frames differ from SGI's. Where a routine reads a stale stack word the rebuild reads the same slot: `0x456c4`'s frame is SGI's 48 bytes, so bit 15 of its halfword at +58 comes from the same stack word (the differential harness fills the stack with random words and compares).
- A serial number of ten or more characters in `0x50d6c` (above).
- Timing: the rebuilt routines run fewer instructions than SGI's. The stock run waits for the NUMAlink to come up with a loop that reads the Hub's network-interface status and the real-time counter in turn until a deadline measured from an earlier stamp; the build that ran fewer instructions before the stamp waits a few thousand polls longer. The comparison treats those reads as one timed wait, as it does the Hub's other polled registers (`tools/compare/promtrace.py`, `IP27_TIME`).
