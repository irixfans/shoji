# IP27 CPU PROM 6.156, work package s4b: from the partition check to the jump into the BASEIO image

Status: written 2026-11-24 for the rebuild package `pk_s4b`, which was not carried to main. Main's IP27 PROM covers
this stretch (the run between the two console lines named below) in its own packages (the named work units of the rebuild, `an` to `as`, see [the PROM notebook](../../notebooks/prom.md)). This page describes the
stock run and is not checked against main's code.

Written from the shipped 6.156 payload (container sha256 `0dbd5d5f...`) and the stock request trace on QEMU's `origin200`
(machine `origin200`, one processor, the PROM's own reduced BASEIO copy). The trace covers reset to the first line the
BASEIO image prints, 146,291,250 records; this package is the last 15.5 million of them, from the end of the line "Testing/Initializing all
memory ... DONE" to that banner. Grades: **established** = read in the instructions and seen in the trace; **observed** = seen in the
trace only; **inferred** = read in the instructions only (a path the trace never takes); **unknown**. Trace results are model behaviour,
not hardware. Addresses are flash offsets; the code runs through the mapped window (`0xc00000001fc00000 + off`), from the RAM copy
the PROM makes of itself (physical 0x1a00000 + off).

## What the machine does here

1. The partition check ("Checking partitioning information ... DONE", then "No other nodes present; becoming partition master") walks
   the router table the discovery phase built: a header whose word at +8 counts 512-byte entries, entry *i* at table + 512*i.
   Fields used: byte +0x20 kind (1 node, 2 router), halfword +0x22 the node or router id, word +0x24 flags (bit 16, bit 28, bit 30, bit 31),
   byte +0x28 side, halfword +0x30 the entry across the link, byte +0x33 and +0x43 link flags, bytes +0xa1 the router's id, six 16-byte
   port records at +0x40. Established that the walks read these; what the flags mean is inferred from the walks.
2. "Loading BASEIO prom ..." gunzips the PROM's own copy of the BASEIO image (a gzip stream held in the image at flash 0x74e00 + the
   segment's offset) into the node's memory at 0x1c00000 and sums it (inferred from the stores to 0x1c00000 and up, which the trial
   compares; the source and the sum are read in the instructions).
3. The loader then calls `fn_045f8` (SGI's cache-flush-and-jump routine, in package c, the cache routines), which flushes both caches (about 83,000 records of
   `cache` requests) and jumps to the segment's entry point, 0xa800000001c00140 on node 0. The BASEIO image runs from there; its first
   console byte is the banner "BASEIO PROM Monitor SGI Version 6.156  built 11:05:48 AM Nov 18, 2003 (BE64)". Everything after the
   jump belongs to that image, not to the CPU PROM, and the comparison ends at the banner text.

## Where the code runs

Every function of this package runs from the RAM copy (virtual `0xc00000001fc...`, physical `0x1a....`; the first block of each is a
`tb` record with `pa` in that range). After the jump the BASEIO image's own code runs at physical 0x1c00000 and up.

## Routines

| Address | Behaviour | Grade |
|---|---|---|
| 0x326d0 | store the byte `a0` at the output pointer (statics + 28712) and advance it | established |
| 0x326e8 | next byte of the source stream: the doubleword in statics + 28696, high byte first, reloaded from the pointer at +28688 every eight bytes; the count is at +28704 | established |
| 0x2a144 | running CRC-32 (table at data + 28776, state at data + 30176); a null buffer restarts it; returns the complement as a sign-extended word | established |
| 0x29ef4 | feed the 32 KiB window's `wp` bytes (statics + 28728) to the CRC, then to the byte sink at +28760 one at a time; add `wp` to the output count at +28768 and clear `wp` | established |
| 0x28f78 | gzip's Huffman table builder: the bump allocator at statics + 28736/28744, 16-byte entries (extra-bits code at 0, bits at 1, value or next-table pointer at 8), error codes -2 and -3 | established |
| 0x28a48 | decode literal/length and distance codes, copy matches inside the window, flush when `wp` reaches 0x8000; saves the bit state (statics + 28772/28776) and `wp` only on success | established |
| 0x298b4, 0x29f70, 0x2a0f4 | dynamic-block reader, block header (last flag, 2-bit type; types 0 and 1 call 0x296c8 and 0x295a4, which this run never reaches), and the block loop with a final flush | established (type 2); inferred (0 and 1) |
| 0x2a220 | gunzip driver: magic at STR + 32328, method 8, flags skipped (FHCRC, FEXTRA, FNAME, FCOMMENT), inflate, trailer CRC and length | established |
| 0x2a718 | place a segment: gunzip (type 3) or copy (type 0) from `src` to `dst`, then sum it with 0x2a840 and compare with the segment's checksum | established (gunzip); inferred (copy) |
| 0x2a9a0, 0x2ac04, 0x2aa0c, 0x2a614, 0x478d0 | segment-header helpers: version note, magic `JFKSWCSM` at +64, segment lookup by name, the partition number from the environment | established |
| 0x47c9c | the loader: header from the PROM's copy (bit 0 of the flags clear) or from the BASEIO flash part behind the Bridge (set: window at widget 8, offset 0xc00000, Bridge control bit 31, bus-error guard, retry from the PROM's copy), find the segment, load, jump | established (internal copy); inferred (flash path) |
| 0x2a674 | log the entry point and hand over through 0x045f8 with flags 6 (flush both caches) | established |
| 0x3958c, 0x3d138, 0x3a64c, 0x3a7dc | Hub I2C master write, ID EEPROM read and write with the 16-byte header cache at statics + 28824, promlog append (log offset at data + 21380) | established (cache path of the read); inferred (writes) |
| 0x44c94, 0x3d124, 0x3a5ac, 0x3a60c, 0x3bb8c, 0x3cdb4 | small readers and taggers of Hub registers and router records | observed |
| 0x3a2d0, 0x3a3a4, 0x3b844, 0x393cc, 0x4a90c | router record lookup, link probing, link joining, link-field swap, record-chain tagging | observed |
| 0x484c0, 0x482f0, 0x491e8, 0x4899c, 0x492d0 | master choice and notification, node retirement | observed (the first three), inferred |
| 0x4b5fc, 0x4b438, 0x4b33c, 0x4add4, 0x4afd0, 0x4abb8, 0x4aa70, 0x54d88, 0x4c61c, 0x4c980 | router ids, port masks, consistency checks, environment limits | observed |

## State

- Statics (`$gp` slot -32504 = 0xc00000001fcdddd0): +28688 source pointer, +28696 source word, +28704 bytes left, +28712 output pointer,
  +28720 window, +28728 `wp`, +28736 heap, +28744 heap end, +28752 byte source, +28760 byte sink, +28768 output count, +28772 bit buffer,
  +28776 bit count, +28824 ID EEPROM header cache.
- Data (`$gp` slot -32496 = 0xc00000001fcc4cc8): CRC table +28776, mask table +30136, code-length order +29800, length and distance
  bases and extra bits +29880..+30072, CRC state +30176, promlog offset +21380.
- The image header at flash 0x74e00: magic at +64, version at +72, segment count at +120, then 128-byte segment records from +128:
  flags at +16 (low three bits: 0 raw, 3 gzip), data offset +24, entry +32, load address +40, raw length +48, length +56, checksums +64 and +72.

## Hardware seen

The traced run on this one-node machine reaches only the console transmit register, the real-time counter, the machine-type word and
the Hub registers the node-number readers use; the I2C master, the flash window and the router links are not touched (inferred for the
code that reaches them).

## Limits of this rebuild

When this was written, the routines 0x46790, 0x4a308, 0x4a5e0, 0x48634, 0x4966c, 0x49a20, 0x49bc4, 0x4a008, 0x48b08, 0x4b778 and
0x4bccc (the partition check's driver) stayed SGI's bytes. Paths the traced run never takes were rebuilt from the instructions and
not verified. Main's later packages have changed this list; this page does not track them.
