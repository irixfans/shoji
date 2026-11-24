# O2 PROM `firmware` segment (4.18): the network stack, mbufs, sockets, UDP, IP and ARP

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`), from a scan of it for call sites and
address words, from the module map's record of which routines the stock boot to the first `Option? ` ran (QEMU's `o2`,
R10000 offering, console=d, AutoLoad=No), and from stock routines run under Unicorn. Addresses are run-time addresses. Grades: **established** =
read in the instructions and reproduced by running the stock routine under an emulator against recorded inputs; **observed**
= seen in the trace only; **inferred** = what a field or name means; **not run** = read in the instructions, never executed
by the stock boot. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{net_stack,net_stack_regs,net_sys}.rs`; the replay is `net_stack_tests.rs` over
`tests/net_stack_stock.txt` (102 scenarios), recorded by `tests/record/net_stack_stock.py`, with the host model in
`net_model_tests.rs`.

## Who calls what (established, by call sites)

- `net_driver_dispatch` (`0x81020c9c`) is the device entry of the Ethernet interface: the MACE Ethernet installer stores its
  address in the configuration tree as the component's driver. Every other routine of the stack is reached through it or
  from the Ethernet driver itself.
- The start-up services routine calls `mbuf_init` and `net_clear_state` once each, after the file-system drivers are
  started. The stock boot to the menu also runs `net_init` and `arp_init`, and the device entry itself (inferred: the initialise
  operation, when the driver start-up walks the tree).
- The Ethernet driver calls the receive routines `ip_input` (`0x81020ff0`), `arp_input` (`0x81026e50`) and `mbuf_alloc` /
  `mbuf_free`, and `arp_resolve` (`0x81026ba8`) from its ioctl. The network loaders (bootp and tftp) call `format_mac`
  and `free_socket`.
- `arp_cache_clear` (`0x8102714c`) and `arp_cache_alloc` (`0x81027154`) are used only by the ARP routines; the module map
  first placed them in the disk module by address.

Not run by the stock boot to the menu: everything but the routines above (probe, open and every packet routine).

## Records (established; names inferred)

All words are big-endian. The stack never owns a driver: the Ethernet driver builds the records the stack reads.

- **Device entry** (the open file's record): `+0` the operation, `+4` the key (non-zero means in use), `+8` a word cleared
  on open, `+0xc` and `+0x10` the buffer and the count (for ioctl the command and its argument), `+0x20` the error code,
  `+0x24` the unit, `+0x28` the per-open block, `+0x2c` the mode (bit 3 set while open and polled, bit 2 a read that
  does not wait).
- **Per-open block**, `0x13c` bytes from the heap: `+0x100` the local port (halfword), `+0x102` the socket index
  (halfword, negative when unbound), `+0x104` to `+0x113` the sender of the last datagram read, `+0x114` to `+0x123` a copy of
  the destination and `+0x124` to `+0x133` the destination record (family, port, address, zero padding; the address words
  at `+0x118` and `+0x128`), `+0x134` the interface record, `+0x138` a halfword set while the driver's poll runs.
- **Interface record** (the driver's): `+2` the largest IP packet, `+4` flags (bit 0 the address is set, bit 8 accept any
  destination), `+8` a 16-byte socket address, `+0xc` our IP address, `+0x28` the transmit routine, `+0x2c` the control
  routine, `+0x30` the poll routine, `+0x48` our Ethernet address.
- **Interface table**: four slots of two words, the driver and the unit (stock holds the address of the driver's table entry,
  the Rust its index plus one; the replay maps one to the other).
- **Socket table** (`0x81062380`): five records of three words, a reference count, a port (a halfword at `+4`) and the head of
  the queue of received mbufs at `+8`. A record with a count of zero or less is free.
- **mbuf**, `0x65c` bytes from the uncached DMA heap: `+0` the packet length (halfword), `+2` 1 while in use, `+4` the
  16-byte sender, `+0x14` where the packet starts after `+0x18`, `+0x658` the next mbuf in a free list or socket queue.
  An mbuf never crosses a 4 KiB boundary.
- **ARP cache** (`0x8106ea10`): 19 buckets of five 12-byte entries: the IP address, the Ethernet address at `+4`, a state
  byte at `+10` (1 used, 2 resolved).

## Device entry (established, Unicorn replay)

`net_driver_dispatch(component, entry)` runs the operation in the entry's first word: 0 `net_init`, 1 open, 2 close, 3 read
and 4 write (both through `ifstrategy`), 6 read status, 7 poll, 0x10 ioctl. Poll returns -1, as does any other
operation. The component argument is not used.

- `net_init`: clears the interface table, runs each driver's set-up, then `arp_init`. Returns 0.
- Probing (`0x81020518`): for each driver, ask its probe for unit 0, 1, 2 and so on until it answers negative. A non-zero
  answer takes the first free slot; with all four taken it prints "too many Ethernet cards: at most 4 are supported" and
  stops probing altogether.
- Open: allocates the per-open block if the entry has none (failure: error 8). A unit of 4 or more, or a non-zero key, frees
  the block and fails with error 0x14, as does a unit with no controller. The table is probed first when slot 0 is empty. The
  driver's open runs; if it fails the block is freed and the entry's error returned. Otherwise the polling word is cleared
  and the mode's polled bit set. A negative unit reads the words before the table in stock; the Rust finds no driver.
- Poll: runs the interface's poll routine once unless it is already running, and clears the entry's error.
- Read status: the length of the first queued datagram, or error 3 when the queue is empty.
- Close: clears the polled bit, runs the driver's close, drops the socket reference and frees the block.
- ioctl 0x6e01 binds the port in the argument: error 8 if the entry is already bound, error 0x10 with "out of socket
  buffers" when all five sockets are in use. 0x6e03 sets the interface address from the word the argument points to
  (family 2 at `+8`, address at `+0xc`), sets the address-set flag and sends an ARP request for our own address (a
  duplicate-address probe). Any other command goes to the interface's control routine.

## Read and write (established)

`ifstrategy` needs the entry's socket index to name a socket with a positive count; otherwise "socket not bound" and error 7
("bad socket reference" first when the index is set but the socket is dead).

- Read (1): unless the mode says not to wait, loop on the idle poll until a datagram is queued. Take the first one, copy
  the smaller of its length and the count, copy its sender into the per-open block and free the mbuf. With nothing queued
  the count is set to 0 and the result is 0.
- Write (2): take an mbuf ("ifstrategy: WRITE out of mbufs", error 8, when none); a count of 0x5dd or more prints "datagram
  too large", frees it and returns error 8. The data is copied to offset `0x7c`, the packet starts at `+0x64` (room for the
  Ethernet, IP and UDP headers) and `udp_output` sends it; a negative result returns the entry's error.
- Any other operation prints "ifstrategy: bad function", error 8.

## Sockets (established)

`socket_bind(port)` returns the socket already bound to the port with one more reference, or the first free one set up
for it (count 1, empty queue). `socket_find` looks for a positive count and the low 16 bits of the port. `free_socket(i)`
rejects an index of 5 or more ("is not a valid socket index"), drops one reference, clamps a negative count to zero with a
message, and when the count reaches zero frees every queued mbuf. `socket_enqueue` copies the 16-byte sender into the mbuf and
appends it; a socket holds eight, and the ninth is freed and reported as 0.

## mbufs (established)

`mbuf_alloc` takes the head of the free list or a fresh block from the DMA heap; a block that would cross a 4 KiB boundary is
set aside on a reject list and another asked for. A null heap result prints "cannot allocate mbuf" through the panic routine.
The mbuf is cleared (length, offset, next), marked in use and counted; at 256 in use with DEBUG or VERBOSE set it prints
"WARNING: internal mbuf maximum exceeded". `mbuf_free` ignores an mbuf not in use. With fewer than 40 free it goes on the
free list; otherwise it returns to the DMA heap and every reject block goes back to the ordinary heap. A count below zero
panics with "mbufcnt < 0". `mbuf_init` zeroes the count, the free head and the free count (not the reject list).

## IP and UDP input (established)

`ip_input(interface, mbuf)` drops, freeing the mbuf and printing `"<reason> error"` when DEBUG is set, a packet that is
shorter than 20 bytes or its own header length ("ip hdr len"), fails the header checksum ("ip cksum"; the stock switch for
this check is a variable that holds 1 and nothing sets), claims a total length below its header ("ip len") or above the
bytes held ("ip pkt len"), has options (header over 20 bytes, "ip options"), or is a fragment ("ip fragments": the more-
fragments bit or any offset; the don't-fragment bit does not count). A packet addressed to someone else is freed
silently unless the interface accepts any destination. UDP (protocol 17) goes to `udp_input`; any other protocol is freed.

`udp_input` drops a datagram under 28 bytes in all ("udp hdr len"), one whose length field exceeds the IP length ("udp pkt
len"), or, when the UDP checksum switch (the `_udpcksum` variable, default 1) is on and the datagram carries a checksum
(non-zero), one whose checksum over the pseudo-header fails ("udp cksum"). It strips the headers, finds the socket for the
destination port ("udp port" when none), records the sender's port and address and enqueues; a full queue prints "udp
sktbuf".

## IP and UDP output (established)

`udp_output` backs the packet's start up by 0x1c bytes (failing with "udp_output failure" when that would be negative), fills
the pseudo-header, ports and length, and, when checksums are on, the checksum, which becomes 0xffff when it computes to
zero. The TTL is 255. `ip_output` sets version 4 and header length 5, writes the next identification (a halfword counter that
starts at 0), keeps only the don't-fragment bit, takes our address as the sender if the sender is zero (by a host-part test),
refuses a packet longer than the interface's limit ("ip packet too large to xmit", mbuf freed, result -1), then fills the
header checksum and calls the interface's transmit routine with the interface, the mbuf and a 16-byte destination.

`in_cksum(mbuf, length)` sums the packet from the mbuf's start through the library's one's-complement routine, byte-swapping the
result when the start is at an odd address, and returns the complement. A length longer than the mbuf holds is cut and
prints "in_cksum, ran out of data, %d bytes left".

## ARP (established)

The bucket of an address is `((ip >> 16) xor ip) and 0x7fff` modulo 19.

- `arp_init` clears the cache and the last-entry pointer; `arp_flush` clears the address of every entry in use and the
  last-entry pointer.
- `arp_cache_alloc(ip)` takes the first entry of its bucket whose state byte is zero; with all five in use, the entry at
  the eviction counter's position (the counter advances modulo 5) is cleared and reused. The entry is marked used and gets
  the address.
- `arp_whohas(interface, ip)` broadcasts a request (hardware type 1, protocol 0x800, our addresses, the wanted address) and
  waits for the entry to be marked resolved by polling the idle routine, with a two-second one-shot timeout whose handler
  jumps back to a saved point. It makes three tries and then clears the whole cache and prints "ARP couldn't resolve
  network address.". Asking for our own address sends the request and returns at once (a duplicate-address probe). An
  mbuf shortage prints "arpwhohas: out of mbufs.". The previous signal handler and timeout are put back on success only.
- `arp_resolve(interface, ip, out)` returns the last entry used when its address matches. Otherwise, with DEBUG set it
  prints "arpresolve ip %s -> ". A broadcast address (host part all ones) gives the broadcast Ethernet address; our own
  address gives nothing ("net destination is local host"); else the cache entry is found or allocated, asked for if it is
  not resolved, and its Ethernet address copied out and remembered as the last entry. The stock first compares the address
  with all ones as a 64-bit sign-extended value, never matching; the Rust keeps only the host-part test that catches it.
- `arp_input(interface, mbuf)` frees a packet under 28 bytes or not of protocol 0x800, or one whose sender Ethernet address
  is ours. A sender address equal to ours prints "duplicate IP address!! sent from ethernet address: " and the sender's
  address and, for a request, is answered; otherwise the sender's cache entry, if there is one, is marked resolved with its
  Ethernet address. A packet for another target address is freed. A packet for us creates the sender's entry when missing, and a
  request is answered by turning the packet round: sender and target swapped, our Ethernet address filled in, opcode 2, and
  transmitted to the requester. Any other opcode is freed.

## Differences from stock

- The interface table's first word is the driver's index plus one, not the address of its table entry.
- Frames on the stack differ in address; the fixture names stack addresses alike.
- The `setjmp` buffer of the ARP wait is a static of the Rust (`ARP_JUMP`); stock keeps its own.
- A negative unit number in open reads the words before the stock table; the Rust finds no driver (the same error).

## What was run

- **Unicorn replay**: 102 scenarios in `tests/net_stack_stock.txt` run the stock routines with the heap, console, timeout
  and signal routines and the Ethernet driver replaced by stand-ins that log what they were asked. Each gives the return value,
  the log, every changed word of the watched records and the changed statics. The Rust runs the same inputs over a model of
  memory. The recorder regenerates the file byte for byte from the stock segment.
- **Trace**: `mbuf_init`, `net_clear_state` and `arp_init` run in the stock boot and write only RAM statics, which the
  comparison does not cover; the Rust boot calls the first two at the same point. `net_init` and the device entry are reached
  only through the Ethernet installer, still omitted.
- Not run: any packet on a real boot, the Ethernet driver's own calls, the library routines (checksum, address text and host
  part), which the replay runs as SGI's code and the Rust calls in their own modules. The host model stands in for
  them in the Rust tests, so the Rust call into those modules is only compiled.
