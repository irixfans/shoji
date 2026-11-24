# O2 PROM `firmware` segment (4.18): network loading (bootp, tftp, tape directories)

Not yet independently reviewed.

Emulator results are model behaviour, not hardware. No packet crossed a real network: the behaviour below is proven
against the stock routines run under an emulator with a scripted device, not against a server.

What the twenty-three routines at `0x81029ca0` to `0x8102bfa8` do, in our words: the `tftp` device a path such as
`bootp()host:file` or `network(0)tftp()host:file(member)` opens, the BOOTP exchange that finds our address and the
server's, the TFTP read-only transfer, and the reader for tape-directory (tpd) files that lets a member of a tape image be
read from the server. Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, addresses are
run-time addresses) and from running the stock routines under an emulator on scripted scenarios with the firmware around
them replaced by logging stand-ins. Grades: **established** = read in the instructions and reproduced by running the
stock routine, compared with the Rust line by line; **inferred** = what a name, field or value means; **not run** = read
in the instructions, no scenario reached it.

Rebuilt in `windo2/prom/firmware/src/net_boot.rs` (layouts in `net_boot_regs.rs`, the interface records of the network
stack it shares in `net_stack_regs.rs`); its host test replays `tests/net_boot_stock.txt`, recorded by
`tests/record/net_boot.py` from `tests/record/net_boot_scenarios.py`.

## Who calls what (established, by call sites and the table)

The routine at `0x81029ca0` is the second of three registration routines the ARCS path code runs from a table at
`0x81054270` (the disk volume header filesystem, this one, the tape volume filesystem), each of which enters a device
name with the routine that serves it. Here: the name `tftp`, served by `0x81029cd8`, for the component-type mask `0x10`.
That routine is the file-system entry the ARCS I/O code calls with a call block (`fsop`), whose words are the
operation, the component, the device driver routine, the file entry, the text after the device name, and a pointer to
the packet buffer this module allocates at open (0 when there is none).

The ELF loaders compare a file's driver with `0x81029cd8` to learn that it cannot seek backwards. The tape volume
filesystem's own open (calls at `0x8102f1c0` and `0x8102f29c`) uses the routines at `0x8102bcc0` (is this a directory)
and `0x8102bd60` (find a member). No other code calls into this range. The module calls the network stack through the device driver routine in the call block (a write sends a UDP
datagram, a read waits for one, a control request binds a port or sets the interface address) and, directly, the
stack's Ethernet-address formatter (`0x81020bf0`) and socket release (`0x81020e6c`). It also calls: the heap-backed
packet-buffer pair of the ARCS I/O code, `printf`, the environment (`getenv`, `setenv`, and the string-table set that
does not write flash), the timeout timer and its signal vector, the idle poll, the clock's seconds, the dotted-address
parser and printer, the progress spinner, `setjmp` and `longjmp`, and the libc string and byte-swap helpers.

Flags: `DEBUG` (word `0x810720d0`) turns on the progress text, and a level of 2 or more adds per-block text; `VERBOSE`
(`0x810720d4`) turns on the user-visible lines and the progress spinner. Both are the mirrored environment variables. The
variables the open reads are `netaddr`, `srvaddr` and `gateaddr`; it writes `netaddr` (flash too), and `dlserver` and
`dlgate` (string table only).

## State (established)

Four 0x30-byte records, one per controller (`0x8106f788`): the number of the last block received (-1 until the server
first answers, 0 until block 1), a finished flag, the block's data pointer, the read position in it and what is left, the
server's port and ours (halfwords), and a copy of the tape-directory entry of the member being read (a 16-byte name, its
first block and its size, from `0x28`). Two more words: the last transaction number (`0x8106f780`), and a jump buffer
the timeout handler returns through (its signal is 14). `tftp_helper` (`0x81029de4`) zeroes the records and sets every
block number to -1; `tftp_init` runs it and registers the name.

## The device entry (`0x81029cd8`; established)

A request whose file position has a non-zero high word fails with 7 at once. Otherwise the operation selects:

| op | request | result |
|---|---|---|
| 0 | probe | 0 when the component's type is 0x25 (network), else 7 |
| 1 | open | `bootpopen` |
| 2 | close | `bootpclose` |
| 3 | read | `bootpread` |
| 4 | write | 21 (read-only) |
| 5 | directory entry | 4 (bad descriptor) |
| 6 | read status | how many bytes are ready |
| 7 | file information | a 0x44-byte record |
| other | | 20 |

An error sets the file entry's error word and returns the same code.

## Open (`0x81029e30`; established)

1. The packet-buffer pointer is cleared. With `DEBUG`: `bootpopen: ctlr %d, file %s`. A controller number of 4 or more
   prints `controller number too large: %d` and fails with 7. The controller's record gets block -1 and no member.
2. A write mode (bit 2) fails with 21; a directory mode (bit `0x400`) with 7; a path of 511 or more characters with 12.
3. The text after the device is split on its first `:` into host and file (no colon: no host), and a `(` in the file
   part to a `)` into a member: a missing `)` prints `Unmatched parenthesis in file name` and fails with 7. A host
   of 64 characters or more, or a file of 128 or more, prints `host name too long: %s` or `file name too long: %s` and
   fails with 7.
4. If `netaddr` is set and not empty it is parsed. The default text `192.0.2.1` additionally prints a warning that it is
   the default and how to change it (the text is kept in the Rust source with the stock address). A value that does not
   parse prints `$netaddr is not a valid Internet address` and fails with 31. The interface address is set through a
   control request, and a negative answer prints `Unable to set interface address` and fails with 7. Then `srvaddr`:
   unset, empty or not an address only prints a debug line and leaves the BOOTP exchange to find the server. A good one
   becomes the destination; then `gateaddr`, if set, is parsed too, and an address that does not parse (debug line) also
   sends the open on to BOOTP, while a good one becomes the next hop. With both settled the open prints `skipping BOOTP ...`
   (debug), keeps the file name as given, and takes the server's name from `srvaddr`.
5. Otherwise BOOTP runs: the destination is the broadcast address on port 67; port 68 is bound (failure: `bootp bind
   failed`, 7); the request is built from the name's host and file and our address (0 when unset); with no address the
   interface is made promiscuous (flag `0x100`) so the reply addressed to it is received. After a good exchange the
   open prints (debug) the reply's server name, server address, file, our offered address and the gateway; an offered
   address is set on the interface, announced with `Setting $netaddr to %s (from server %s)`, stored in `netaddr` with a
   real `setenv`, and the promiscuous flag is cleared; a non-zero server address goes to `dlserver` and a gateway to
   `dlgate`; the destination becomes the server (with the gateway as next hop). A reply with no file name prints
   `File %s not found on server %s` (verbose) and fails with 14. A failed exchange prints a four-part "No server for ..."
   message (verbose), releases the entry's socket when its number is above 0, and fails with 34.
6. The TFTP connection is opened (below); a failure prints `bootpopen: tftp connect fails` (debug) and fails with 7.
   For a plain file with `VERBOSE` it prints `Obtaining %s from server %s`.
7. For a member: with `DEBUG` a line with the first block's byte count and offset, then the first block must be a tape
   directory (`Remote file ... format not valid: first block is not a tape directory`, 7) and must hold the member
   (otherwise the directory's non-empty entries are listed, one per line as `<name>`, size and first block, and the open fails
   with 7). With `VERBOSE`: `Obtaining %s(%s) from server %s`.
8. Any failure frees the packet buffer if one was allocated and returns its code (7 when the code was 0).

## Close (`0x8102ac80`) and status (`0x8102bb54`, `0x8102bbc0`; established)

Close stops the timeout, frees the packet buffer, and if at least one block has arrived and the transfer is not
finished sends an abort. Read status sets the entry's count to the bytes left in the block in hand and returns 0 when the
entry's position is the record's position and some are left, else returns 3. File information writes a 0x44-byte record (the name, the position, the
component type and an attribute byte: file, or directory when the mode asks) into the entry's buffer; for a tape member
the name is the member's and the size its size.

## BOOTP (`0x8102ad34`, `0x8102ae24`, `0x8102afbc`; established)

The request is 300 bytes (0x12c): operation 1, hardware type 1, address length 6, a transaction number from `get_rand`
(0x400 up to but not including 0xffff), seconds field 5, our address, our hardware address (copied from the interface),
the server and file names when the open had them. The exchange sets the timeout signal's handler, sends the request,
arms a five-second timeout, and reads until a datagram is acceptable: at least 300 bytes, operation 2, our transaction
number and our hardware address (each rejection prints a debug line saying which). On a timeout it adds 5 to the seconds
field and sends again, up to eight times in all; then it restores the old timeout and handler and returns -1. A reply
resets both and returns 0.

`get_rand(lo, hi)` takes the clock's seconds as four bytes b0..b3, computes `((b1*b2 + b0)*b3)` as a signed word,
shifts it right arithmetically by the seconds' low three bits, and returns its absolute value modulo `hi - lo`, plus
`lo`. The calls use a fixed non-zero range.

## TFTP (`0x8102b0d4` to `0x8102b9fc`; established)

Open allocates the packet buffer, clears the record and sends the read request (opcode 1, the file name, a zero,
`octet`, a zero) to the server's port 69 from a fresh local port (the transaction number plus one, masked to 14 bits;
the transaction number is made from `get_rand` the first time). The previous socket is released and the port bound before
each try. It waits 30 seconds for the first block, and sends the request again up to four times; then it fails with
32 (`TFTP: no response from server`, debug). A bind failure prints `tftp bind failed` and fails.

A packet is handled (`tftprecv`): shorter than four bytes is ignored (debug text). Once a block has arrived, a
packet from another port or another address than the server's is ignored. The opcode must be 3 (data) or 5 (error): an
error packet (verbose) prints `TFTP error: %s (code %d)` and fails, with 5 when the text starts with `Device or
resource busy` and 33 otherwise; anything else is ignored. The first data packet fixes the server's port and may change
the destination address (`TFTP server address changed to: %s`). A block that is not exactly the next one is
acknowledged again and ignored. A good block is kept in the packet buffer (its data pointer starts after the four-byte
header), is acknowledged, and a block shorter than 512 bytes marks the transfer finished.

Read of the next block (`tftpread`): with no connection (block number negative) it prints `tftpread: internal error, no
connection` and fails; when the transfer is finished it returns 0; otherwise it waits up to five times, 30 seconds each,
acknowledging the last block again between tries, then prints `Server timeout ... Giving up.` and fails with 32.

The acknowledgement is opcode 4 and the block number; the abort is opcode 5, error number 3. Each is sent as six bytes
though four are defined, and a read request is sent four bytes longer than it is: the extra bytes are stack contents in
stock and are not compared.

## Reading a file (`0x8102a988`; established)

`bootpread` serves a read at the entry's position. A target ahead of the current position is reached by reading and
discarding (blocks in hand first, then new ones); a target behind it is refused with 8 and a count of 0 (`Backward
seek to ...`, debug). In a tape member the position past the member's size ends the read with a count of 0. Then it
copies from the blocks in hand, fetching further ones as needed, up to the entry's count (cut at the member's end),
and stores the bytes copied as the entry's count; a short copy is not an error. With `VERBOSE` a spinner runs for the
duration. The offset a record stands at is the number of 512-byte blocks received past the member's first, less the
block in hand, plus the read position in it.

## Tape directories (`0x8102bcc0`, `0x8102bd60`, `0x8102bed8`, `0x8102bf48`; established)

A directory is one 512-byte block: the magic `0xaced1234`, a checksum word that makes the 128 words sum to 0, and from
offset `0x20` twenty entries of 24 bytes (a 16-byte name, a first block and a size). `tpd_valid` accepts the magic with
a zero sum; the byte-swapped magic is accepted without checking the sum, after swapping the header and each entry's
two words in place (`Tape is swapped tpd format.`, verbose). `tpd_find` takes a name plain or in brackets, drops one
leading slash, matches at most 16 characters against each entry's name, and copies the 24-byte entry out; the name `/`
matches without an entry and gives a made-up one (name `/`, first block -1, size 0). `tpd_list` prints every entry whose
size is not zero.

## Quirks kept (established unless noted)

- The block-number test compares the next block number as a 32-bit value with the packet's 16-bit one, so a file of more
  than 65535 blocks cannot be read past block 65535.
- A missing or malformed `srvaddr` or `gateaddr` is not an error: BOOTP runs.
- The interface is made promiscuous when the request carried no address and stays so if the reply offers none.
- The transaction number doubles as the local port seed for TFTP.
- `get_rand` with `hi == lo` divides by zero (not run; the calls never do it).

## What was run

`tests/record/net_boot.py` runs the stock routines under Unicorn in 99 scenarios, each a short script of memory writes
and routine calls against a scripted device. The device is a stand-in that logs each control, write and read request
and hands back the datagrams the scenario queued; the heap, the console, the timeout and signal calls, the idle poll,
the environment, the clock, the dotted-address printer and the registry call also log. The Ethernet-address formatter and
the socket release run as they are in the segment, on the socket table. The scenarios cover registration, the call-block
dispatch for every operation, `get_rand` over four clock values, the request builder and the reply test with every
rejection, the exchange answered, answered after bad replies, retried and abandoned, every packet case of the receiver
(short, wrong port, wrong server, bad opcode, error and busy packets, a repeated block, a wrong block, a short last
block), the wait and the read with timeouts, the open of a file with and without retries and its four failures, reads
within and across blocks, forward skips, a backward seek, the end of a file and of a member, status, file
information, close with and without a buffer, every directory case (valid, swapped, bad sum, find by name, in
brackets, with a slash, the root, a prefix, list), and the open path: addresses set, quiet, with a gateway, the default
address, by BOOTP with its variations, a member, and each failure named above. For each call the log of requests,
the return value, the words changed in the watched memory and the transaction number are dumped; the Rust replays the
same scenarios on a model of the same stand-ins and compares all of it. Not on a real network and not on the console:
nothing reaches this code until the filesystem table is filled and the boot loader rebuilt; no BOOTP or TFTP exchange
with a real server has been run, so retry timing and a live server's behaviour are unverified.

## Not run, read only

- Division by zero in `get_rand`.
- Freeing a socket that still has datagrams queued: the release is the network stack's code, run in the recording but
  replaced in the host test by a stand-in that stops if a datagram is queued; the stack's own test covers it.
- A real server: retry timing against real latency, a server that answers from another port or address mid-transfer,
  and a transfer past 65535 blocks.
