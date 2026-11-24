# IP27 CPU PROM 6.156: Bridge slot probing, IOC3 set-up, console-device test and NIC part parser (flash 0x3e7cc-0x41efc)

Written from the shipped image (container sha256 `0dbd5d5f...`, payload offsets = flash offsets), the stock request trace on
QEMU's `origin200`, and the chips pages for the Bridge family, the IOC3 and the Crossbow. Trace results are model behaviour, not
hardware. Grades: **established** = read in the instructions and seen in the trace; **observed** = seen in the trace;
**inferred** = read in the instructions only (a path the stock run never takes) or a name taken from the chips tables;
**software expectation** = a meaning taken from public Linux headers or the chips pages.

All twelve functions the stock run executes in this range are rebuilt; the other 25 starts in the range (`0x3e87c`, `0x3e8f4`,
`0x3ec74`, `0x3ecb8`, `0x3ecfc`, `0x3ed94`, `0x3f1a8`, `0x3f4e4`, `0x3f7cc`, `0x3f900`, `0x40264`, `0x402e8`, `0x40510`,
`0x40594`, `0x406bc`, `0x40e84`, `0x41094`, `0x411c0`, `0x412e8`, `0x41410`, `0x419cc`, `0x41b68`, `0x41b8c`, `0x41d20`,
`0x41df4`) never run before the banner and stay SGI's bytes. `0x419cc` is called (by `fn_3ff10`) but is not in the executed
list because the stock run never reaches that call.

## The machine around it

Node 0's Bridge-family widget is widget 8, addressed uncached at `0x9200000008000000` (nasid in bits 39:32, widget in 31:24).
Its widget ID word, at +4, reads `0x4c00206d` in the trace: part `0xc002` (bits 27:12), manufacturer 54 (bits 11:1), a Bridge
(established; chips Bridge page). An XBridge is part `0xd002` and a PIC `0xd102`/`0xd112`, both with manufacturer 36.

| Address | What | Grade |
|---|---|---|
| bridge + `0x20000 + n * 0x1000` (+ `0x100` for function 1) | PCI configuration space of device `n` | established |
| bridge + `0x204 + 8n` | device register `n` (low word): bits 11:0 and bit 12 hold the window's address, bit 13 and up other flags | observed, inferred for the bits |
| bridge + `0x104` / `0x174` | interrupt status (Bridge) / interrupt view (XBridge); bit `0x800` is read as "a bus timeout happened" | inferred |
| device window of `n` | `0x200000 + n * 0x200000` for `n` below 2, else `0x400000 + n * 0x100000`, under the bridge: device 2 is at `0x9200000008600000` | established (the IOC3) |
| window + `0x20178`, `+0x20170` | 16550 UART at IOC3 offsets `0x178` (port A) and `0x170` (port B) of its super-I/O region, one byte per register | established |
| window + `0x2c`, `+0x30`, `+0x34`, `+0x38` | IOC3 `int_out`, one-wire control, GPIO control set, GPIO control clear | software expectation (chips IOC3 page) |
| `0x9000000010000090` (word) | boot flash machine-type word, non-zero on the Origin 200 | established (same as package b) |
| `0x9200000001c00160` + nasid << 32 | Hub PI local register written for the 3Dlabs device | inferred |

PCI ID words are device in the high half, vendor in the low: IOC3 `0x000310a9`, QLogic 1020 `0x10201077`, 3Dlabs `0x00093d3d`.

## Common conventions

- Arguments follow the n64 ABI. The stock code keeps 32-bit ints sign-extended; the rebuild uses 64-bit values wherever the
  numbers are device numbers (below 256), which gives the same results for every value the PROM passes.
- A device/function address is packed by SGI into one word and unpacked again (`slot` in bits 39:32, nasid 55:48, widget
  47:40); `fn_3e918`, `fn_3f6b8` and `fn_3eebc` do the same arithmetic. In range (`slot` below 128) it is the address
  `0x9200000000000000 + (nasid << 32) + (widget << 24) + (slot << 12) + (function << 8) + 0x20000`.
- Messages are read in place from flash by their offset (listed in the source). They are SGI's text and are not copied.
- Every rebuilt function has SGI's frame size, so SGI callees run at the stock stack addresses. The frames' contents differ
  (declared in `origint/prom/divergences.d/i.txt`).

## fn_3e7cc, fn_3e824: IOC3 serial port set-up (established, run once each)

`fn_3e7cc(ioc3)`: with `u = ioc3 + 0x20000`, byte stores in this order: `u+0x17e` := 0; `u+0x17b` := 0x80 (divisor latch on);
`u+0x179` := 0; `u+0x178` := 0x5f (divisor 95); `u+0x17f` := 6; `u+0x17b` := 3 (8N1); `u+0x179` := 0; `u+0x17c` := 3;
`u+0x17a` := 7; `u+0x17a` := 1. Then byte reads of `u+0x17d`, `u+0x178`, `u+0x17d`, the second one returned. The register
names in the 16550 sense: +6 modem status (written, SGI's quirk), +3 line control, +1 interrupt enable / divisor high, +0
divisor low, +7 scratch (written 6), +4 modem control, +2 FIFO control. `fn_3e824` is the same on port B (`+0x170`..`+0x177`), but
its three closing reads go to port A's `+0x17d`, `+0x178`, `+0x17d` (observed; kept). Both are assembly because the last read
sits in the delay slot of the return and SGI's function is exactly 88 bytes.

## fn_3e918: window address of a bridge device (established)

`fn_3e918(bridge, slot)` returns the address of the device window as in the table above, with bit 19 set when slot bit 7 is
set (never in practice): `0x9200000008600000` for slot 2 of node 0 widget 8 (observed). Pure arithmetic, no requests.

## fn_3e9ac: check that a device is an IOC3 and enable it (0x3e9ac, established; paths marked inferred never run)

`fn_3e9ac(flags, bridge, slot, name, quiet)` returns 0 or 52.

1. `win = fn_3e918(bridge, slot)`. Zero (inferred): if `quiet` return 52; else (printing "FAILED" first when
   `flags & 0x10` or `flags & 0xf == 3`) print the "could not get the ioc3 base addr" message with `name`, report error 52 with the
   tag "No IOC3 base", return 52.
2. Read config word 0 of the slot. If it is not `0x000310a9` (inferred): `quiet` returns 52; else print "FAILED" under the same
   flag test, print "Target PCI device is not an IOC3 (PCI_ID = ...)" with a second read of word 0, report 52 with the tag
   "Target is not an IOC3", return 52.
3. `quiet` set: return 0 with no further request.
4. Read BAR0 (config +0x10) and device register `slot` (+0x204+8*slot); the expected BAR0 is that register shifted left 20 bits.
   If they differ, or the command word's bits 2:1 are not both set (a read of config +4 happens only when BAR0 matched): print
   "Target IOC3 not initialized ... forcing initialization" (inferred; run only on a mis-set slot), then read-modify-write the
   device register: clear its low 13 bits, read again and OR in (window offset >> 20) | (widget << 4), store, write config +4 :=
   `0xffff0006`, config +0xc := `0xff00`, then write BAR0 := device register << 20 (a third read).
5. Always (observed): read IOC3 `+0x2c`, write it back with bit 30 cleared, write `+0x34` := `0x3000e0`. Return 0.

## fn_3eebc: give a PCI device its window and enable it (0x3eebc, established for an IOC3; others inferred)

`fn_3eebc(bridge, kind, slot, func, id, sub)`, no result. `kind` is the board class passed down by the callers.

1. Read the bridge's widget ID word; if the part is `0xd102` and manufacturer 36, `shift` = 1; otherwise read again, and if the part
   is `0xd112` and manufacturer 36, `shift` = 1; else 0 (each condition re-reads the word, up to four reads; observed two for
   the Bridge). `dev = slot - shift`.
2. `v = fn_27abc(dev, widget)` (the bridge's window value for the slot; its result for slot 2 is `0x8600000`, observed).
   `window = (func << 19) | v | (bridge & 0x800000)`.
3. Config command word := command | 6 (read, then write), then device register `dev` := (old & ~0x1fff) | ((window >> 20 | 0x1000)
   & 0x1fff) (read, then write; observed `0x18001004` to `0x18001086`).
4. By `id`: `0x10201077`: BAR0 := window, BAR1 := window, done. `0x93d3d` (inferred): read the local nasid
   (`fn_5ac1c`), write the doubleword `((widget & 0xf) << 8) | 2` to Hub `0x9200000001c00160 + (nasid << 32)`, write the
   expansion ROM word (config +0x30) := ((window + 0x2ffff) & 0xffff0000) | 1, BAR0 := window. Any other id except the IOC3
   (inferred): BAR0 := window, read BAR0 back, and if bit 2 (64-bit BAR) is set clear BAR1. The IOC3 (observed): BAR0 := window,
   then, when `kind == 33` and `slot < 4`, or `kind & 0xf0 == 0x70` (observed kind 33, slot 2): call `fn_276c4(sub, bridge, slot)`;
   if non-zero, `fn_443d0(bridge, &module, &slot_no)` and print the PCI-bus sanity message with them; then the same with
   `fn_2716c` and the serial PIO message.

## fn_3f410: is this IOC3 on the dual-serial PCI card? (established)

`fn_3f410(window)`: write `window+0x34` := `0x200000`; read `window+0x30`; clear a 128-byte buffer (`fn_4667c`); read the NIC through
`fn_41990(window+0x30, buf)`; if bit 21 of the first read was set, write `window+0x38` := `0x200000`. A result other than 0 or 1 returns 0.
Else search the buffer for `030-1657-` then `030-1664-` (`fn_41e5c`): either found returns 1, neither 0 (chips: the dual-serial
card).

## fn_3f6b8: probe one device slot (established; both the early return and the full path ending in `fn_27ae0` are run)

`fn_3f6b8(bridge, kind, slot, sub)`: build the configuration address of the slot; read BAR0 (config +0x10); non-zero returns.
Else read the ID word, call `fn_3eebc(bridge, kind, slot, 0, id, sub)`; if the ID word read again is the IOC3's, call
`fn_3f410(window)`; when that is 0 call `fn_27ae0(window, cfg)`.

## fn_3ff10: is the IOC3 the console device? (0x3ff10; the paths through the nvram test are run, the rest inferred)

`fn_3ff10(handle, cfg, ctx, verbose, report)` returns 1 (usable) or 0.

1. `nasid` = bits 39:32 of `handle`. `fn_58b60(nasid, path A, 0, 0, 0)` (a hardware-graph lookup): if it succeeds (>= 0) return 1.
2. Read config word 0 at `cfg`; not the IOC3's: return 0. (observed read)
3. `nv = handle + 0x80000`. `fn_27024(nv, ctx)` zero (nvram invalid): print the message and return 1.
4. Read 128 bytes of the console setting (key 17) from the nvram into a buffer (`fn_3c674`), parse it (`fn_26e34`): zero returns 1;
   -1 sets module and slot to -1; else `module` = result >> 16 (arithmetic) and `slot` = its low 16 bits sign-extended.
   (observed: the parse returns 0 in the stock run.)
5. Resolve the base I/O's own module number (inferred from here on): read the flash word `0x10000090`; zero: ask `fn_04010` / `fn_46dc0`
   for it, and if that is negative read the word again to pick one of two paths (B when non-zero, C when zero) and do a hardware-graph
   lookup into a doubleword (`fn_58b60`, then `fn_55590`); non-zero: path B. A zero result prints the "new module found" message and
   returns 1.
6. Ask for the current console, its widget and the slot for `handle`'s widget (`fn_549b8`, `fn_2702c`, `fn_419cc`). If the module
   numbers (16-bit) differ: with `report & 1` print the "not the console" message, return 0. Equal and the slot (low 4 bits) equals `slot`:
   print the "Using console at slot" message when `verbose`, return 1. Else if the flash word is non-zero and `slot == 25`:
   "Using console at MotherBoard" when `verbose`, return 1. Else "not the console" when `report & 1`, return 0.

## fn_40368: read a device's PCI ID with a bus-error trap (0x40368, established)

`fn_40368(bridge, slot, func, widget, out, report)` returns 1 when the device answers cleanly, else 0.

1. `fn_27b80(bridge)`; zero returns 0.
2. Arm a fault catcher (`fn_5aee4(jmpbuf, &old)`, a setjmp that also records the previous catcher). If it returns non-zero
   (a bus error came back to it): `fn_5af4c(old)`, `fn_045bc(0x2000)`, `fn_27b80(bridge)`, return 0.
3. Load word 0 of the device's configuration space (address as in "common conventions"), store it in `*out`, restore the
   catcher, delay `0x2000`. An absent device (slots 3 to 7 here, observed) raises a bus error on that load: the exception
   handler writes the faulting instruction's address to Hub `0x9200000001000020`, so the load is placed at SGI's address for
   it (function offset `0xf4`, `0x4045c`) to make that doubleword identical (observed, compared).
4. Read the widget ID word; if the part is `0xd002` and manufacturer 36 read `+0x174`, else `+0x104`; bit `0x800` clear returns 1.
   Set: `fn_27b80(bridge)` when `report` is non-zero, print the "Bridge timeout, pci_id 0x%x" message with `*out`, return 0.
   (observed: `0x104`, clear.)

## fn_41538: classify a NIC part-number string (0x41538, established for the ids the stock run sees)

`fn_41538(s, flags, out)` returns a kind code.

1. `out` non-zero: copy the key "Name" into a buffer, fetch the "Name" token of `s` (`fn_3da74`), copy it to `out`.
2. `s` null or empty: return 33.
3. Key := "Part". Loop over the tokens of `s` (`fn_3da74(s, key, tok)` returns the rest, zero at the end): a token is compared
   (`fn_3726c`, 9 bytes) in this order with the 19 prefixes at flash `0x70fe8` (16 bytes apart); first match sets: indices 0, 1 to 38;
   2, 3 to 33; 4, 5, 6 to 34; 7 to 35; 8 to 41; 9 to 38; 10 to 42; 11 sets bit 7 of `*flags` and keeps the code; 12 to 17 to 33; 18 to 39.
   No match and no code yet (code 0): code := 33; if the flash word `0x10000090` is zero or `fn_50fc0(local nasid)` is non-zero, print "Found an
   io Board with nic %s" and look up `nonicbaseio` in the hardware graph: failure gives 32, success prints "Found NO NICs. Assuming BASEIO
   board"; else print "Found NO NICs. Assume BASEIO. part is %s". Return the code at the end of the string.
   Observed: the first token matches prefix 13 (code 33), the second matches none and keeps the code.

## fn_41990, fn_41e5c: helpers (established)

`fn_41990(reg, buf)`: calls the NIC reader `fn_3a980(table 0x5bc8, reg, buf)` and returns its result (assembly for the
saved-ra slot at `0(sp)`). `fn_41e5c(hay, needle)`: first position in `hay` where `needle` occurs, or 0; it calls `fn_54e20`
(length) twice and `fn_3726c` (compare) at every position (assembly: it is the per-byte loop, and the Hub timer advances with the
instruction count).

## Unverified

Paths the stock run never takes, read only: `fn_3e9ac` steps 1, 2 and 4's re-initialisation; `fn_3eebc` for ids `0x10201077`,
`0x93d3d` and everything but the IOC3, its second and later reads of the widget ID word, and its two message calls; `fn_3f410`'s
failed-NIC return and its two returns of 1; `fn_3ff10` from step 5 on and the printing branches; `fn_40368`'s timeout branch (the fault
path itself runs five times); `fn_41538`'s `out` branch, prefixes other than 13 and the fallback prints.

**Covered by the differential harness** (`tools/ip27prom-diff`: SGI's bytes and the rebuild's run on scripted inputs, callees stubbed, the traces compared; results on the rebuild at this commit). `fn_3f410` with a failed NIC read, with each part-number search hitting (the two returns of 1) and with neither, with the NIC's GPIO bit set and clear: every register access and callee call matches. `fn_3e9ac`, `fn_3eebc`, `fn_3ff10` and `fn_41538` stay read-only.
