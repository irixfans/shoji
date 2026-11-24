# O2 PROM `firmware` segment (4.18): the MACE PCI bridge, configuration access, the driver registry and the slot scan

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`), from the stock request trace of it on
QEMU's `o2` (R10000 offering, console=d and console=g, AutoLoad=No) up to the first `Option? `, and from stock routines run
under Unicorn. Addresses are run-time addresses. Grades: **established** = read in the instructions and either seen in the
trace or reproduced by running the stock routine under an emulator against recorded inputs; **observed** = seen in the trace
only; **inferred** = what a register, value or name means; **not run** = read in the instructions, never executed by the
stock boot. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{pci,pci_regs}.rs`; the replay is `pci_tests.rs` over `tests/pci_stock.txt`, recorded by
`tests/record/pci_stock.py`.

## Who calls what (established, by call sites)

The installer table (`0x810542c8` onwards) holds the SCSI early-init routine and then the PCI start-up (`0x81011f28`), both
run under the root. The early-init registers one driver record per Adaptec chip with `pci_register`; the start-up then scans
and calls each matching driver's attach routine. The Adaptec code calls the configuration read and write directly (six
callers). Nothing else calls the registry's removal routines (`0x81011974`, `0x8101221c`, `0x810122e4`, `0x81012344`) or the
lane helper (`0x81011bb4`): no routine calls them directly and no word of the image holds their addresses (code that builds an address from two halves was not searched for).

## The bridge (established, trace; names inferred)

Registers at `0xbf080000`, 32-bit accesses: `+4` the error flags, `+8` the control word, `+0xcf8` the configuration
address, `+0xcfc` the configuration data. The routine at `0x81023e30` (called first thing by the start-up) stores 10 in a
RAM word (the limit on SCSI controllers that the disk and tape routines compare a controller number with; not a bridge
register), writes 0 to the error flags, then `0xff000500` to the control word, in that order.

Configuration address: bit 31 set, the device select at `0x800` per slot (slot 1 is `0x80000800`), the register's
word offset in the low byte. Bit 31 of the error flags reads set after an access that no device answers (inferred: a master
abort; the QEMU model returns all ones with the flag set).

## Configuration read (`0x81011c74`; established, Unicorn replay of every register 0 to 0x47)

Writes the address `(reg & 0xfc) + addr` to the address register, reads the data register, then reads the error flags. If
bit 31 is set it reads the flags again, writes them back with bit 31 cleared and returns all ones. Otherwise the result by
register offset: 0, 2, 4, 6 the halfword (the low half for offsets 0 and 4, the high half for 2 and 6); 8 to 15 the byte of
the word the offset selects; 0x10 to 0x24 in steps of 4 the whole word; anything else the whole word as well, and
for offsets from 1 to 0x3f (signed compare) it first logs "pci_get_cfg: accessing 0x%x" at level 4 through the start-system
log routine. The log is a quiet routine on an ordinary boot.

## Configuration write (`0x81011d88`; established, same replay)

Writes the address, then reads the data register (always, whatever the register: the old word). Then by offset: 0, 2, 8 to
11 and 14 are refused with the log "pci_put_cfg: writing to reserved reg 0x%x" at level 4, nothing more is written. 4 and 6
merge a halfword into the old word (low half for 4, high for 6) and 12, 13 and 15 merge a byte (lane by offset and 3);
both write the address a second time and then the merged word. 0x10 to 0x24 in steps of 4 write the value whole, after the
address a second time. Any other offset logs "pci_put_cfg: accessing 0x%x" when below 0x40 (signed) and writes the value
whole. The return value is 0. The read-before-write also happens for the whole-word and refused cases; it is a request in
the trace.

## Driver registry (established for register, find and the helpers; removal routines not run)

A driver record is words: attach routine, detach routine, a third routine, vendor `0xc`, device `0x10`, revision `0x14` (all
ones for any), and at `0x18` a halfword of flags, bit `0x80` meaning the start-up must not attach it.

- `pci_register` (`0x810118a0`): both routines must be non-zero, else it prints "pci_register: no attach/detach functions
  defined" (always, not only in debug) and returns -1. A two-word node (next, record) is taken from the heap, zeroed and
  pushed on the front of the registry; failure to allocate prints "pci_register: malloc failed" and returns -1. Returns 0.
- `pci_find_reg` (`0x81011ac8`): walks the registry from the front and returns the first node whose record's vendor, device
  and revision fit the three words it is given; zero when none. The fit test (`0x81011a74`) needs equal vendor and device and
  either equal revisions or all ones on either side. With the debug word set it prints a line per record and "match" or
  "no match".
- The debug word (`0x81055880`) is read by the registry and the scan and written by nobody; it is always zero. The
  Rust keeps it as a static so the printing is reachable from the tests.
- `0x81011974` (not run, no caller): removes a record. For each device whose attached binding names the record it calls the
  detach routine and clears the binding when its flags have bit 0 set, else it returns -1 at the first such device; then it
  unlinks the record's registry node (not freed) and returns 0.
- `0x8101221c` (not run): for every device whose owner word equals the argument (the scan sets the owner to 0), detaches its
  binding if any, frees the binding and unlinks the device from the device list (the device stays allocated).
- `0x810122e4` (not run): finds the device whose context is the first argument and allocates 8 bytes holding the node's own
  address and the second argument; the node is not linked or kept. Stock stores through the result without a null check; the
  Rust skips the store for a null result (heap exhaustion, not reproduced).
- `0x81012344` (not run): finds the device with that context and removes and frees the first node of its tag list whose
  second word equals the argument. Nothing ever adds to a tag list.

Helpers: `0x81011c14` takes the base address register's read-back with the low four bits cleared and returns the lowest set
bit's value, never above 1 MiB (1 for an I/O register); `0x81011c4c` returns 0x1000 for sizes up to 0x1000 and
the size rounded up to 0x1000 otherwise (its first argument, the slot, is not used); `0x81011bb4` returns the byte offset
with its lane within the word reversed. All three are replayed over a range of inputs.

## Slot scan (`0x81011f28`; established by the trace and the replay)

Under the given parent node it runs the bridge write, then adds the child "MACE-PCI" (class 4, type 0x26, version 1,
revision 10) through `AddChild` and keeps the node. Slots 1 to 3 (addresses `0x80000800`, `0x80001000`, `0x80001800`) are
visited in turn; the window cursor starts at `0x1000` and is shared across slots. For each:

1. Read the vendor. Zero or `0xffff` (an empty slot answers all ones) skips the slot.
2. Take a 0x28-byte device record and a 0x4c-byte context from the heap, both zeroed; the device gets its vendor, device id
   (offset 2) and revision (byte at offset 8); the context the configuration address and the cursor as it stands.
3. Write 0 to the command register (offset 4), which also turns off decoding.
4. Unless the vendor is `0x1014` with device `0x22` (an IBM PCI-to-PCI bridge, inferred from the ids), step the base address
   registers from offset 0x10 to 0x27: write all ones, read back; a register with bit 0 set (I/O) is left; a memory one
   with some address bit set gets its size by the helper, is written with the cursor ORed with `0x80000000`, and the cursor
   advances by the window size. The size of the last memory window is kept in the device record.

After the three slots, in slot order, each device found is looked up in the registry and, when a record fits and its flags
lack `0x80`, the record's attach routine is called with the record, the device's context and the bridge's tree node
(three word arguments, the return value ignored). Each device is then pushed on the front of the device list, so the list
ends in reverse slot order. The routine returns 0.

On QEMU's `o2` slots 1 and 2 hold a `0x9004`/`0x8078` Adaptec controller each and slot 3 is empty; the trace shows the
sizing (a 256-byte I/O register and a 4 KiB memory window) and the 36 requests per slot that the replay reproduces.

## What was run

- **Request trace (console=d and console=g)**: the rebuilt segment with the SCSI and Ethernet installers still omitted
  makes the scan's requests identical to stock (528792 requests for console=d, 609386 for console=g, RAM stores
  identical, console text and the graphics screendump identical). The stock requests the Adaptec attach code makes through
  the bridge are inside its omitted stretch; the skip windows were widened to cover that stretch from the end of the scan.
  The scan, the control writes and the AddChild of the bridge are established by this comparison. `pci_register`, the
  matching and the attach call are not reached (no driver is registered while the SCSI code is omitted).
- **Unicorn replay**: 13 scenarios in `tests/pci_stock.txt` run the stock routines with the bridge modelled by a table of
  devices; the helpers, every configuration offset 0 to 0x47 for reads and writes, the error path, the registry with and
  without debug printing, the removal routines (`0x81011974`, `0x8101221c`, `0x810122e4`, `0x81012344`) and the scan with
  and without a registered driver, a skipped bridge chip and an empty bus. The Rust runs the same inputs: bridge accesses, allocations,
  log and console text, driver calls, return values, and the memory and statics afterwards are compared. Bridge reads are
  answered from the transcript, so the check is that the same accesses come in the same order and the data read is used the
  same way.
- Not run: the removal routines on a real boot (none calls them), the attach routine's own behaviour (the SCSI group's),
  a null heap result in the scan (stock stores through it and so does the Rust; allocator failure is not modelled).
