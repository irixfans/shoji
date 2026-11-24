# IP27 CPU PROM 6.156, work package h: I/O console probing, the I2C arbiter, string helpers, L1 display digits and the 1-wire ROM read (flash 0x371ac-0x3e07c)

Written from the PROM payload (version 6.156, built Nov 18 2003, 908,752 bytes, run in place from flash), read as
instructions, and from the stock request trace on QEMU's `origin200` (2,942,547 records, one processor, node 0).
Trace and emulator results are model behaviour, not hardware. Addresses are flash offsets unless a full address is
given; the code runs through the mapped window `0xc00000001fc00000 + offset`. Grades: **established** = read in the
instructions and seen in the trace; **observed** = seen in the trace only; **inferred** = read in the instructions
only (the path did not run, or a meaning was deduced); **software expectation** = from a public driver or datasheet;
**unknown**.

## What the package covers

The range holds 127 functions; the stock run executes 23 of them before the banner (blocks listed in `executed.txt`).
Those 23 are rebuilt in `origint/prom/src/pk_h.rs`; the rest stay SGI's bytes. Arguments are in `a0..a5` (n64
convention) unless stated. "Window" means the 64-bit uncached address `0x92<<56 | nasid<<32 | widget<<24` of a
Crosstalk widget on a node.

| Flash | Size | What it does |
|---|---|---|
| 0x371ac | 128 | Quiesces a bridge's interrupt state (below). |
| 0x3726c | 168 | String compare of at most `a2` bytes, loading whole words. |
| 0x37314 | 184 | Checks a bridge's id word and reports a bad one. |
| 0x373cc | 456 | Walks the eight PCI slots behind a bridge for an IOC3 and hands the slot on. |
| 0x37594 | 892 | PCI config-space diagnostic over the eight slots of a bridge. |
| 0x37a94 | 468 | Reads a bridge's board name, classifies it, runs the diagnostic and the IOC3 search. |
| 0x37c68 | 392 | Looks for an I/O console behind a node's widget 0. |
| 0x37df0 | 64 | Calls the hook function a PROM-global slot holds, if any. |
| 0x37e30 | 36 | Passes the display handle to one fixed routine. |
| 0x38f24 | 116 | Formats and sends one L1 display command. |
| 0x38f98 | 72 | Turns a nibble into a digit character and sends it. |
| 0x3978c | 456 | The I2C arbiter: waits for the bus-free code on a node's junk-bus UART. |
| 0x3a980 | 88 | Reads a token through a reader record (hand assembly, see below). |
| 0x3aaf0 | 64 | `strcat`. |
| 0x3bc04 | 108 | Shows a byte as two hex digits on the L1 display. |
| 0x3c674 | 172 | Copies a substring one byte at a time with a pause after each. |
| 0x3c720 | 32 | Indexes a byte of a string, 0 for a null string. |
| 0x3da74 | 288 | Finds `key:value` in a `;`-separated list. |
| 0x3dd68 | 136 | One byte step of the 1-wire CRC-16. |
| 0x3ddf0 | 108 | Reads eight bits from a 1-wire port. |
| 0x3de5c | 124 | Writes eight bits to a 1-wire port. |
| 0x3ded8 | 380 | Reads a 1-wire ROM code through a port record and checks its CRC-8. |
| 0x3e054 | 40 | Initialises a reader record and calls its start routine. |

Not rebuilt and left as SGI's bytes because the stock run never executes them before the banner: the other 104
functions of the range, among them 0x3722c (a "no PCI id" test), 0x37944 (the prober for node-controller parts, called
by 0x37c68), 0x3866c (2172 bytes) and the large block 0x39124-0x3a980.

## Pointer tables addressed from gp

SGI's code keeps constants in a table of doublewords addressed from `gp` (set at 0x02154 to `0xc00000001fce5028`, i.e.
flash 0xe5028). The entries this package uses are read in place from flash, as SGI does (not device accesses):

| gp offset | Value | Used for |
|---|---|---|
| -31184 | `0xc00000001fc6dfe8` | base of the string pool for most messages (flash 0x6dfe8) |
| -31200 | `0xc00000001fc65fe8` | second string pool (flash 0x65fe8) |
| -31216 | `0xc00000001fc5dfe8` | third string pool (flash 0x5dfe8) |
| -30208 | `0x9200000001c00020` | Hub IIO_WCR through the node alias (add `nasid << 32`) |
| -30200 | `0x9200000008000000` | widget 8's window |
| -30856 | `0x9200000001800000` | the node-alias PI block (PI_CPU_NUM is +0x20) |
| -30784 | `0x9200000001a20000` | the junk-bus UART (data at +0, status at +8) |

Strings are SGI's own and are read from flash, never copied; the offsets are named in the Rust source. The two CRC
tables (CRC-16 parity nibbles at flash 0xd9720, CRC-8 at flash 0xd9620) are likewise SGI's bytes read in place; the
image the user supplies must carry them.

## Bridge helpers

**0x371ac, interrupt quiesce.** Given a widget window `w`. Reads the id word at +4 (4 bytes) up to three more times:
the chip is a PIC when the part number (bits 27:12) is 0xd102 and the manufacturer (bits 11:1) is 36, or when the same
holds for part 0xd112; the reads happen in the order part, manufacturer, part, manufacturer, stopping at the first
match. A PIC gets two 64-bit stores, 0 at +0x108 (interrupt enable) and all ones at +0x110 (interrupt reset). Any
other part gets two 32-bit stores, 0 at +0x10c and 0xffff at +0x114. Every part then gets a 32-bit 0 at +0x12c. Observed
(three calls, all on the Bridge-family path, widget 8); the PIC path is established from the instructions.
Register names are from the chips Bridge and PIC pages (software expectation).

**0x37314, id check.** Arguments: window, a name string for messages. Reads the id word once. When bit 0 is clear it
prints "Bad bridge id register value (LSB != 1)". When the part number is none of 0xc002, 0xd002, 0xd102, 0xd112 it
prints "Bad bridge id" with the name, the four accepted parts and the part seen. It returns the part number, or -1 when
either message was printed. Observed once, valid id. The unknown-id and LSB paths are inferred.

**0x3726c, compare.** Compares two byte strings for at most `a2` bytes, loading the aligned word that holds each byte
and shifting the byte out, so a byte read reaches memory or a device as a 4-byte load. Zero length returns 0. Stops
with 0 when both bytes are zero or when the count is used up; returns -1 or 1 when the byte from the first string is
smaller or larger. Established.

## Console search

**0x37c68, find I/O console.** Arguments: window, an output record (56 bytes at `a1`), `a2`, a flag `a3`, `a4`.
It clears a 56-byte scratch record, then arms the PROM's fault catcher (0x5aee4 with a 13-doubleword buffer and a
doubleword for the previous catcher) and reads widget 0's id word at +4 of `0x92<<56 | nasid<<32`. If that read
faults it prints "Exception while probing for I/O console by cpu in SLOT %s" (slot string from two helpers), then
"A I/O console could not be found", restores the catcher and returns. Otherwise it restores the catcher, takes the
part number and branches: parts 0xc002 and 0xd002 (Bridge, XBridge) go to 0x37a94 with the window of widget 8 on the
same node; parts 0, 0xd000 and 0xd100 go to 0x37944 with the widget-0 window; any other part does neither. Finally,
when the first doubleword of the output record is zero and `a3` is non-zero it copies the 56 scratch bytes to the
record (0x549dc). Observed: widget 0's id is read twice with a Bridge-family part and the widget-8 path is taken; the
fault path is inferred.

**0x37a94, probe a bridge for the console.** Arguments: window, output record, `a2`, diagnostic flags, `a4`, `a5`.
Reads IIO_WCR (8 bytes) of the node; if bit 17 is clear and the helper at 0x444b0 (flags, window) says so it asks
0x443d0 for a halfword and a word and prints "diag_bridgeSanity: ... FAILED" with them. It clears a name buffer's first
byte, copies the widget's name string (window + 180) into it (0x41990), parses a number from it (0x41538, base 0) and
looks for a "Laser" field in the name with 0x3da74 into a 32-byte buffer. Kind 33 always, kind 113 on widget 15 and
kind 119 on widget 12 run the config-space diagnostic (0x37594) and, if that returns non-zero, print
"diag_io6confSpace_sanity: ... FAILED"; either way they clear the 16-byte "Laser" buffer with 0x57afc and store that
call's return value, the buffer's address on the stack, at +40 of the output record. Then, when `a5` is zero it calls
0x4421c (window, flags); and for kinds 33, 113 and 119 it calls the IOC3 search (0x373cc) with the window, the kind,
the record, `a2`, the flags and `a4`. Observed once, on widget 8; established for the code flow, inferred for what the kind numbers name. The stored stack address in
the output record is a dangling pointer once the function returns (observed).

**0x373cc, IOC3 search.** Arguments: window, `a1`, `a2`, `a3`, `a4`, `a5` (`a4` bit 0 is a verbose flag). For slot 0
to 7 it calls 0x40368 (window, slot, offset 0, widget, address of a word, 1), which reads the PCI id of that slot. A
non-zero result is a present device; with the verbose flag it prints "glc: pciid 0x%x in slot %d". When the id is
0x000310a9 (IOC3) it calls 0x3f6b8 (window, `a1`, slot, `a4`), builds the slot's config address
`0x92<<56 + nasid<<32 + widget<<24 + offset` (offset 0x200000 times slot+1 for slots 0 and 1, `0x400000 + slot<<20`
for the others) and passes it to 0x3f410; a zero result ends the search by returning what 0x27bdc returns for
(window, `a1`, slot, `a2`, `a3`, `a4`, `a5`). When the loop ends it prints the warning "Cannot find IOC3 on this
BASEIO.May have a problem finding a console". Observed: slot 2 is the IOC3 on this model.

**0x37594, config-space diagnostic.** Arguments: flags `a0`, window `a1`. Bits 3:0 of the flags are a mode (2 returns 0
at once; 3 prints every device), bit 0 prints a "Running io_config_space diag" line, bit 4 is verbose, bit 6 means
write-only. It arms the fault catcher; if that returns non-zero (a fault) it prints "diag took an exception", runs
0x3ecfc and 0x3ecb8, prints the error-state banner pair with 0x3ec74, logs code 82 ("Took an exception") with 0x58a40
and returns 82. Otherwise for slot 0 to 7 it reads the slot's PCI id with 0x40368 (as above). Known devices are the
IOC3 (id 0x000310a9; expected command/status 0x2800000, BAR0 0) and a Qlogic SCSI (0x10201077; 0x2000000, BAR0 1).
Verbose or mode 3: it reads the class/revision word at +8 of the slot's config space (0x20000 + slot*0x1000 from the
window) and prints the device line. For a known device without bit 6 it reads command/status (+4, 4 bytes) and prints
a miscompare message if it differs from the expected value, then reads BAR0 (+0x10, 4 bytes) and prints a miscompare
message if it differs; with bit 6 it skips both reads. Every known device then gets a 4-byte write of the expected BAR0
value to +0x10. After the loop it prints "No IOC3 or IOC4 found" when no IOC3 was seen and "Found %d Qlogic devices
BASEIO; expected %d or more" (with 1) when none was; each message and each miscompare adds an error. It restores the
catcher; with errors it logs code 53 and returns 53; otherwise, when verbose or mode 3, it calls 0x548b0 and returns 0.
Observed on widget 8: slots 0 and 1 are Qlogic, slot 2 is an IOC3; reads of +4 return 0x2000000 / 0x2000000 / 0x2800000,
reads of +0x10 return 1, 1, 0, and the BAR0 writes are 1, 1, 0. Established. The miscompare and exception paths did not
run (inferred).

## The I2C arbiter

**0x3978c.** Arguments: node `a0`, a time allowance `a1`, an optional pointer `a2`. Reads the Hub real-time counter
through 0x5ad4c as the start time, and returns -11 when 0x05ea8 (node) says the node cannot talk to its L1 controller.
It then reads PI_CPU_NUM (8 bytes) of the node twice, each time right after a call to 0x5485c (node), and forms two
expected bus-free codes: the register value plus twice the low nibble of the call result plus 222, and likewise plus
230. It polls the junk-bus UART at `0x9200000001a20000 + nasid<<32`: status doubleword at +8 (bit 0 is data ready) and
data doubleword at +0 (low byte). Phase one waits until a byte that is neither code is present; phase two stores the
current time through `a2` when it is not null, then waits until one of the two codes is present; phase three requires
the same code to stay for 250 real-time units, going back to phase two when it changes. Every pass of a wait that
finds nothing reads the real-time counter and returns -4 when it is past start + allowance. A stable code returns 1
when its bit 3 is set, otherwise 0. The code stores nothing to the device. Observed: 42 calls, 834,402 status polls in
one wait; chips documents this routine as `i2c_arb` (inferred label).

## L1 display digits

**0x38f24.** Arguments: record `a0`, position `a1`, character `a2`. Formats "dsc %x %c" into the record's buffer at +440
(0x581b4), calls 0x541c0 (record, 0) and, if it is not negative, 0x53f34 (record, 0, 0, 0); returns the first negative
result or 0. **0x38f98** turns a digit `a2` into an ASCII character (below 10: `'0'+d`; otherwise `'A'+d-10` when `a3`
is zero and `'a'+d-10` when it is not) and calls 0x38f24 with the record and position unchanged. **0x3bc04** takes a
column `n` and a byte `v`; it calls 0x38f98 with the display handle from 0x04010 for the high nibble at column 2n-1 and
for the low nibble at column 2n, both with `a3` 0. **0x37e30** passes the display handle (0x04010) to 0x26244 and
returns its result. Observed (display handle and L1 traffic are outside this package). The chips naming of the L1 display
command is inferred from the format string.

**0x37df0.** Gets the address of the hook slot with 0x03f98; when the doubleword there is non-zero it fetches the
address again and calls it with `a0`. Established.

## String and reader helpers

**0x3aaf0, strcat.** Finds the end of the destination and calls 0x4cf50 (the string copy) with the end and `a1`
(unchanged); returns the destination. **0x3c720** returns byte `a1` (low 32 bits, zero-extended) of the string `a0`, or
0 when `a0` is null. **0x3c674** copies `a2` bytes of the string `a0` starting at index `a1` into `a3`; the range end
(`a1+a2`, 32-bit) must be below 32759 or only a NUL is stored. Each byte comes from 0x3c720 and is followed by the
delay routine 0x045bc with 200; the result is NUL-terminated at `a3 + a2`, whose address is returned.

**0x3da74, find a key.** Arguments: list `a0`, key `a1`, output buffer `a2`. Clears the first output byte when `a2` is
set and returns 0 for an empty list. For each `;`-separated entry that begins with the key (0x3726c over the key's
length) and has `:` after it, it copies the value into the buffer, at most 31 bytes, stopping before a NUL or `;`,
NUL-terminates it, and returns a pointer to the entry after the value's end (0 at the end of the list). Other entries
are skipped to the next `;`. Observed with the key "Laser" on a bridge name.

**0x3a980 and 0x3e054.** The reader record is at least 24 bytes: pointer at +0, length at +8, words at +16 and +20.
0x3e054 clears +20 and +16, stores the length and the pointer, then calls 0x1ad18 (record) and returns its result.
0x3a980 (source `a0`, length `a1`, output `a2`; the stock run calls it once; rebuilt as hand assembly with SGI's 112-byte frame, because a Rust frame of 128 bytes would put 0x3e054 and 0x1b180 at a different stack depth) stores a zero byte through `a2`, initialises a record on its stack
with 0x3e054 and, if that is not negative, calls 0x1b180 (record, `a2`) until it returns non-zero. Observed once.

## 1-wire

**0x3dd68, CRC-16 step.** Arguments: byte `a0`, pointer `a1` to the 16-bit CRC. It computes the index
`(byte ^ crc) & 0xff`, takes the XOR of two 4-byte table words (indexed by the index's high and low nibble) from flash
0xd9720 as a parity flag, and stores the CRC three times as it goes: `crc >> 8`; then, when the parity flag is set, that
value XOR 0xc001; then the value XOR `index << 6` XOR `index << 7`, all 16-bit stores. Observed.

**0x3ddf0, read byte.** Calls 0x1acec (port) eight times; a negative result is returned at once; otherwise bit i of
the result is the call's return shifted left by i. **0x3de5c, write byte.** Calls 0x18ac8 (port, `byte & (1 << i)` masked
to 8 bits) for i = 0..7, returning a negative result at once, else 0. Observed.

**0x3ded8, read ROM.** Arguments: port record `a0`, serial pointer `a1`, family pointer `a2`, CRC pointer `a3`. Calls
0x18b08 (port) and returns a non-zero result. Otherwise it clears an 8-byte stack buffer with byte stores, then packs
the 64 bytes at port+32.. into it, least significant bit first (bit 0 of each source byte), byte i>>3, and runs the
CRC-8 over the eight bytes using the table at flash 0xd9620, loading each table byte through its aligned word. A
non-zero CRC returns 3. Otherwise it stores, through the non-null pointers, the six serial bytes (buffer bytes 6, 1, then
5, 4, 3, 2, 1... stored in the order destination 0, 5, 4, 3, 2, 1 from buffer bytes 6, 1, 2, 3, 4, 5), the family byte
(buffer byte 0) and the CRC byte (buffer byte 7), and returns 0. Observed.

## Overflow placement

Ten of the rebuilt functions (0x371ac, 0x37314, 0x37594, 0x37a94, 0x37c68, 0x3978c, 0x3bc04, 0x3c674, 0x3c720, 0x3da74;
3,480 bytes) come out larger than SGI's in Rust and sit in the flash tail with a jump at SGI's address; the other twelve
fit in place. Each gains one extra block-entry and one jump; no device request changes.

## State and ordering notes

The functions keep no state of their own. Every device request listed above happens in the order given; the comparison
channel is the request stream, the RAM stores and the console. Frame sizes of the rebuilt functions equal SGI's so that
SGI's callees run at the same stack depth; where the build needed a different size, a pad local keeps it. Stores that
cannot match SGI's are declared in `origint/prom/divergences.d/h.txt`: the functions' own frames (spill slots and
the slots SGI's callees fill), and dead registers that SGI's callees spill (sprintf varargs, fault-catcher buffers,
saved temporaries), whose values depend on the temporaries the rebuilt code leaves in `a4-a7`, `t0-t3`, `at` and `v1`.

## Unverified paths covered by the differential harness

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_371ac` on a PIC (the first part number, the second after the first fails, and a part number with the wrong maker, which takes the Bridge branch) and on an XBridge, and `fn_37314` with the LSB clear, an unknown part, both and a valid id (the two messages with their arguments): all match. The PIC-versus-Bridge choice is therefore shown, not only read.
