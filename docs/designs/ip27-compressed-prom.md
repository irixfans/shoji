# The rebuilt, compressed IP27 PROM

Status: design, 2026-11-26, with the first proof built and run on 2026-11-27 (section 7a). Sections 1, 2, 4, 5 and 6 were redone on 2026-11-27 for the owner's decision that the little-endian half is a whole PROM, not a console ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), amended). The finished layout is not built: the proof compresses 187,881 of the image's 908,800 bytes, not the whole body. It serves the Origin 200 and Origin 2000 (IP27 software platform, PROM 6.156, R10000), and the Origin 2000's base I/O PROM later. Sizes marked "measured" are from files in this repository or the notes it cites; sizes marked "estimate" are arithmetic on those or a planning figure. Not independently reviewed. Ratings are the six of QEMU's SGI manual pages. The budget in section 4 is the first-pass arithmetic. The owner's second review of 2026-11-27 closed its open question (the little-endian half carries its own compiled monitor, all in node flash) and [dual-boot-image](dual-boot-image.md) holds the current sums.

## 1. Why it exists

The two-firmware model ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), [chain-load](chain-load.md)) keeps the big-endian PROM and the little-endian PROM in one flash, with a start-up block in front. The little-endian PROM is the same source built little-endian with the ARC library linked in. The IP35 family has 620,888 free bytes, room for the interim ARC stage but not for a whole second PROM. The IP27 code area is 14 sectors of 64 KiB (917,504 bytes), SGI's 6.156 payload is 908,752 and **8,752 bytes are free**. Neither build fits beside the other as SGI stores one, so the image has to be stored smaller. That is the whole job of this PROM: same behaviour, less flash.

An earlier version of this page sized the image with a 72,932-byte console in the little-endian slot and found 205,761 to 335,212 bytes free. A whole little-endian PROM replaces the console, and section 4 redoes the sum.

## 2. What must fit

| Piece | Size | Source |
|---|---|---|
| Start-up block: five-doubleword template at `0x8` and the stub | under 256 bytes (stub 120, template 40) | measured: chain-load section 3.3, `nodeflash` |
| Pre-copy code of SGI's PROM, kept uncompressed: it brings up memory before anything can be expanded | 32,756 bytes in 120 functions (11.3 of authentic-firmware); this tree's `pre_copy.txt` and `functions.txt` give 118 functions, 32,328 bytes, all below flash `0x5aee4` | measured |
| The decoder, in the same uncompressed region | no figure | not measured; planning figure 8,192 bytes (estimate) |
| The PROM's post-copy code and data, compressed: SGI's bytes, or our rebuild where a function is rebuilt | body 564,153 raw; 255,500 deflated, 199,698 LZMA | measured, authentic-firmware section 11.3 (the body is everything but the monitor stream, so it may include part of the pre-copy code; adding both can only overcount) |
| The nested base I/O monitor | 344,599 bytes as SGI's gzip stream; its ELF is 741,486 raw, 342,425 deflated, 268,458 LZMA | measured |
| The little-endian PROM: its own pre-copy code and decoder (code differs by order), and a body the size of the big-endian one | the same sizes again | assumed: the O2's two builds differ by 0.5 percent deflated (151,538 against 152,310) |
| The ARC library, linked into the little-endian PROM | 47,004 bytes raw, 25,253 deflated | measured on the O2's layer; the IP27's is not measured |
| The nested base I/O monitor, if the little-endian half carries its own | 344,599 gzip, 268,458 LZMA again | assumed the same; the menu and command monitor live in it |
| SGI's original sector 0, for `restore` | 65,536 bytes (one 64 KiB sector, raw) | arithmetic; kept on the install disk on the IP27, see section 5 |

The rebuilt functions are in the body. A Rust function is sometimes longer than SGI's (`0x4d8a8` is 1,320 bytes against SGI's 1,128), and the finished image's total size is not measured.

## 3. Flash, measured

| | |
|---|---|
| Part | 1 MiB, 16 sectors of 64 KiB, byte-wide (established, 108-0170-001 p. 2-3). The fitted part's erase unit is unknown ([D-0032](../decisions/D-0032-flash-erase-safety.md)) |
| Code area | sectors 0 to 13, 917,504 bytes. Sectors 14 and 15 hold the PROM's variables and log and stay untouched by a code flash |
| Stock payload | 908,752 bytes (`0xdddd0`) |
| Free | **8,752 bytes**, `0xdddd0` to `0xdffff` |
| The PROM's byte-sum rule | zero over the first `0xdddd0` bytes, so the layout's sum must be rebalanced by a filler byte, as `tools/pack/overlay.py` does today |
| Free space inside the image today | the rebuild's overflow machinery has 70,728 bytes free below the copy's end, of which 9,764 are left in holes of 472 bytes or less after the overflow functions are placed (prom notebook, 2026-11-25). That space exists only because functions are pinned to SGI's addresses; a relink removes the constraint |

## 4. The budget

Both builds are stored compressed after their own uncompressed pre-copy code and decoder. "Free" is 917,504 minus the sum. The sums are arithmetic on the measured pieces of section 2 and two estimates, the LZMA decoder (8,192) and the start-up block's rounding. The little-endian half is assumed the size of the big-endian half, and the ARC library the O2's size.

| Codec | Little-endian half carries | Start-up block | Big-endian half (pre-copy, decoder, body, monitor) | Little-endian half (pre-copy, decoder, body, library, monitor) | Sum | Free |
|---|---|---|---|---|---|---|
| LZMA | no monitor | 256 | 509,104 | 287,650 | 797,010 | 120,494 |
| LZMA | its own monitor | 256 | 509,104 | 556,108 | 1,065,468 | -147,964 |
| Deflate | no monitor | 256 | 638,555 | 340,960 | 979,771 | -62,267 |
| Deflate | its own monitor | 256 | 638,555 | 685,559 | 1,324,370 | -406,866 |

So **the image fits with LZMA and no monitor in the little-endian half, with 120,494 bytes free (estimate), and in no other combination**. Without the library the same layout is the 738 KB that [D-0021](../decisions/D-0021-one-image-dual-boot.md) estimated.

The owner wants every SGI feature on the little-endian side, and the PROM's menu and command monitor live in the nested base I/O monitor. Either the little-endian half carries its own monitor, which does not fit, or the two halves share one stored monitor, which needs a byte-order answer nobody has given, or the little-endian side's menu is something else. A delta of one build against the other saved 17 percent on the O2's code (D-0021), about 46,000 bytes of the monitor's 268,458, short of the 147,964 needed. The owner answered it on 2026-11-27: the little-endian half carries its own monitor, compiled from our rebuild, with no interpreter and nothing on the Origin 2000's base I/O card ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), second amendment). [dual-boot-image](dual-boot-image.md) measures how it fits: the halves sharing one LZMA stream and SGI's gzip stream regenerated instead of stored, which fits when both halves are built alike.

What the margin has to cover, none of it measured: the Rust rebuild's growth over SGI's code, the decoder, the little-endian build's real size, the library's real IP27 size and the **rebuilt base I/O PROM**: with the 120,494 bytes free, a rebuilt big-endian monitor can grow to about 389,000 bytes LZMA (268,458 plus 120,494, an estimate) before the code area is full with no monitor in the little-endian half. That layout is superseded: the little-endian half carries its own monitor ([dual-boot-image](dual-boot-image.md)). These figures are what [the base I/O step](#6-order-of-work) must check first. A copy of SGI's whole stock image does not fit beside both builds, so `restore` needs the copy on the install disk (section 5).

Not in the budget: any boot badge (about 2.2 KB on the Indy, prom-rebuilds) and the 4 KiB record page the stub reads.

## 5. Compression and the decoder

**Codec.** LZMA, as the owner asked ([D-0021](../decisions/D-0021-one-image-dual-boot.md): "LZMA or better"). It saves 76,141 bytes on the monitor against SGI's gzip stream (344,599 to 268,458) and 55,802 on the body (255,500 to 199,698), measured. The budget above does not need it to fit, and deflate costs less code: SGI's own inflater is five of the 30 functions slice 6 still leaves unrebuilt, and the PROM already uses it for the monitor. The first proof can therefore use deflate and swap the codec later without changing the layout. "Or better" is not measured here: a MIPS branch-converter filter in front of LZMA is a known technique that could help code, and no figure for it is held.

**Decoder size.** Not measured. A no-std Rust LZMA decoder is a few KB (the 8,192 above is a planning figure, an estimate). The decoder runs before anything is expanded, so it sits in the uncompressed region with the pre-copy code and counts against it.

**Where it runs.** In memory, after memory is up, in the step the PROM already has: the copy of its own image to RAM (`Copying PROM code to memory`, the call at `0x55738`; the RAM copy takes flash below `0xdde00`, length word at `0xdd700`, spec-ip27prom-m). The decoder replaces that copy, so the PROM keeps running from a RAM image that is byte for byte the image it runs today, and the existing check "the RAM copy equals the image" is the test. The decoder's output is its own dictionary, so no window is needed beyond the destination. Its state is the LZMA probability table: 5,228 bytes at the smallest setting (no literal context) and 15,980 at the common one (three literal bits), by the format's constants (estimate). That fits the 32 KiB cache-as-RAM region the PROM already sets up at physical `0x100000` as its early stack (observed once at reset, spec-ip27prom-c), so the decoder needs no RAM before the PROM's own memory bring-up has finished. Nothing needs a decoder earlier than the copy. The nested monitor is expanded where the PROM expands it today (`Loading BASEIO prom`); with LZMA that call changes decoder, with deflate it does not.

**The little-endian firmware's place.** On the working route the interim ARC stage is not compressed: it runs in place from flash, entered by the start-up block's little-endian arm through the stub. The stage already runs from flash at the reset vector on the bring-up path, but a link address for another flash offset is new and not proven. In the target the little-endian PROM is a PROM like the big-endian one: its pre-copy code runs from flash and the rest is stored compressed and expanded by the same copy step.

**Pre-copy code stays where it runs.** All of the big-endian pre-copy code lies below `0x5aee4`, so flash `0x5aee4` to `0xdffff` is 545,052 contiguous bytes. The big-endian LZMA body and monitor (468,156) fit there with 76,896 to spare, and the little-endian half's pieces (287,650 with no monitor) do not. That is a layout constraint, not an answer. Either the compressed pieces are chunked into the holes between the pre-copy functions (there are 340,124 bytes of holes below `0x5aee4`: 372,452 minus 32,328, arithmetic), or the pre-copy functions are relinked together. Every pre-copy function is already rebuilt (slices banner and 2 report no unrebuilt function), but some are hand assembly byte for byte equal to SGI's, and whether their jumps relink is not shown.

**Measured on the 6.156 payload (2026-11-27).** The nested monitor's gzip stream starts at flash `0x75e00` (the only gzip header in the image) and is 344,599 bytes, so the compressible body is the flash below it and the part after it. LZMA (raw, lc 3, lp 0, pb 2, 1 MiB dictionary, Python's `lzma`) takes `0x75e00` to `0xdd000` (422,400 bytes, mostly that stream) to 362,064 and all of `0x0` to `0xdde00` (908,800) to 539,255, so the stream already in the image is what limits the first proof's saving. The copy the packed layout replaces is `fn_05668(src, dst, len)`, observed once with the flash alias, `0x9600000001a00000` and `0xdddd0` (spec c2).

**What the install needs from the user's side.** No SGI image is in the repository. The packed image is made on the user's host from their own 6.156 payload by `tools/pack`, as the hybrid images are today, and the shim refuses to erase unless the payload in the node's flash hashes to the source the pack used. SGI's bytes that are not rebuilt stay as bytes inside the compressed body, so **the compressed layout does not wait for a standalone, fully rebuilt PROM**.

**The stock copy.** On the IP35 family a copy of SGI's sector 0 lives in the flash tail. On the IP27 it cannot: the whole compressed layout replaces SGI's, so SGI's sector 0 alone would not restore anything, and a copy of the whole stock image (908,752 bytes, or about 468,000 compressed) does not fit beside ours. On the IP27 `restore` therefore needs the copy of the whole stock payload that the installer saves on the install disk and reads back before the first erase. The owner can overrule this: keeping a 65,536-byte sector copy in flash is affordable (section 4), it just does not give a way back to SGI's PROM by itself.

## 6. Order of work

The IP27 rebuild plan ([prom-rebuilds](../plans/prom-rebuilds.md)) stands, with the compressed layout as a packaging step beside it, not behind it.

1. **Slice 6's unrebuilt functions.** `modmap.py --unrebuilt s6` on this tree lists 30 functions in 11 runs, 23,436 bytes: the five inflate routines (`0x28a48`, `0x28f78`, `0x298b4`, `0x29f70`, `0x2a220`, 5,700 bytes), the I2C write path (`0x3958c`, `0x3a3a4`, `0x3a64c`, `0x3a7dc`), `0x47c9c` (8 functions, 6,552 bytes), `0x4966c` (11 functions, 6,412 bytes), `0x4afd0` (536) and `0x4bccc` (2,384 bytes, a 992-byte frame, about forty callees). The owner counts 31; the notebook counts `0x4bccc` in slice 5's list as well as slice 6's, which is the likely difference (not confirmed). The inflate routines come first because the packed layout and the monitor both use a decoder. Each function follows the pipeline of [prom-rust-pipeline](prom-rust-pipeline.md): spec in our words, Rust, the harness, the stock comparison.
2. **The packed layout, on a hybrid.** In parallel with step 1: a `tools/pack` step that keeps the pre-copy code, adds the decoder and the compressed body, and a decode that replaces the RAM copy. The proof is section 7. It needs no new rebuilt function. It also removes the flash limit that holds back the overflow machinery, if the RAM beyond the image is free for a longer image (not known: what follows the PROM's RAM copy is unread).
3. **A standalone image** with none of SGI's bytes (every function rebuilt, including the unexecuted ones: `functions.txt` lists 1,266 functions and the stock run's slice 6 executes 433). Wanted for the rebuild's own goal (D-0026, G3), and now the input to the little-endian build, which needs every function it runs as source. The big-endian half can keep SGI's bytes inside its compressed body, so the install of the big-endian half does not wait for it.
4. **The base I/O (IO6) PROM** (ruling 13: after the CPU PROM), the next IP27 PROM job: capture slice 7 from `Loading BASEIO prom ..... DONE` to its `Option?` (about 38 million records), and check the size budget in [dual-boot-image](dual-boot-image.md#10-next-steps) before writing code. It is a second image in the monitor's slot, and its little-endian build is the little-endian side's menu. It must also carry the flash commands for the Origin 2000's base I/O card.
5. **First install on a machine**: the full reflash of the code area, one node at a time on a two-node machine, after the proofs above and the sweep of [D-0032](../decisions/D-0032-flash-erase-safety.md) over the longer window. Until then the RAM-staging route proves the little-endian side only.

The little-endian build of the PROM with the ARC library ([prom-rebuilds](../plans/prom-rebuilds.md#the-path-to-the-final-route)) follows the standalone image, and the dual image is packed after it.

## 7. The smallest first proof

On QEMU `origin200` with the user's 6.156 payload and an earlier change's replay, no hardware, no flash write:

1. Pack a hybrid image that keeps the pre-copy functions in place, stores everything else as one deflate stream in the free flash, and replaces the copy step with a decode into the same RAM address.
2. Show the RAM copy equals the stock image byte for byte, which the harness already checks, and that slices 2 to 6 compare identical to the stock captures (requests, RAM stores, console to `Loading BASEIO prom ..... DONE`). The comparer needs no change.
3. Record the free flash that results, and the decoder's size when it is a built object, to replace the estimates in section 4.

It needs: a decoder in the pre-copy region (Rust, new), the answer to whether the five inflate routines can run from flash before the copy or a new inflater is written, and a pack step. A second, cheaper proof does not need the compressed PROM at all: on the Origin 300 (`origin300-prom-desktop`) the round trip IRIX to NT to IRIX to NT in one run, with the installed image rewritten on the way back and the power-loss sweep of `nodeflash` extended to it. That proves the switch of [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md) on the machine that already has the room.

## 7a. The first proof, run (2026-11-27)

Built as `origint/prom/unpack` (the decoder), `tools/pack/ip27pack.py` (the packer) and `origint/prom/pinned.txt`. On QEMU `sgi-origami` `b5d0e2ed2da`, `origin200`, one CPU, the hybrid with all 433 functions of slice 6 in our sources, packed, against SGI's stock captures:

- **Same behaviour.** Slice 2 (to `Copying PROM code to memory ... DONE`, with RAM stores): `requests: identical, 379976`, `ram stores: identical, 4965 records`, `console: identical, 200 bytes`, and `copycheck.py` finds the RAM copy's 0xdde00 bytes equal to the hybrid image. Slice 6 (to `Loading BASEIO prom ... DONE`, no RAM stores): see the prom notebook for the request and console counts. Slices 3 to 5 are prefixes of that run. The comparer needed two rules, both in `origint/prom/packed.d`: SGI's copy loop's flash reads leave the stock trace (`skip`), and the unpacker's leave ours (`skipours`, new). Nothing else changed in the comparison.
- **Layout.** The unpacker keeps SGI's argument convention: `0x5668` becomes a jump to it, and it rebuilds the same `0xdde00` bytes from five pieces: flash `0` to `0x5b000` raw (everything the PROM runs before the copy), two LZMA streams for `0x5b000` to `0x75e00` and `0xca017` to `0xdd000`, the base I/O PROM's gzip stream raw (LZMA saves 60,336 of 422,400 bytes over it, so it stays), and `0xdd000` on raw (data the PROM reads). The model (15,980 bytes) lives in RAM where the gzip stream will be copied last, so the decoder needs no RAM of its own.
- **Sizes, measured.** Decoder 5,208 bytes of code (the planning figure was 8,192). Streams 30,585 and 15,932 bytes for 110,080 and 77,801. Idle flash after packing 128,976 bytes of the code sectors, against 8,752 free in SGI's image. The unpacker adds 18.1 million instructions (slice 2 ends at record instruction 89,983,280 stock, 108,082,993 packed).
- **What the flash reads taught.** The pre-copy code reads data from the flash, not only code: tables up to `0x74de0`, 278 eight-byte blocks over the whole run to slice 6's end, and its main routine's first overflow piece (`0x74ed8`) runs from there too. A first packing that overwrote them diverged at request 235 (a cache tag table). `pinned.txt` lists those 9,044 bytes; the streams go around them in eight chunks.
- **Not done.** The 372,736 bytes below `0x5b000` are still raw: compressing the holes between the pre-copy functions needs the same read check over them. The decoder is LZMA only, with no branch filter. SGI's flash reads through the node window (the copy's own, and any other) are not in the data-read list: the comparison, not that list, shows they do not matter to slice 6.

## 8. Unknowns

| # | Unknown | What settles it |
|---|---|---|
| 1 | The decoder's built size, and the compressed size of the finished Rust rebuild | build the decoder; pack the finished image |
| 2 | Whether the pre-copy functions relink (some are hand assembly equal to SGI's bytes) and whether SGI's inflate routines run from flash before the copy | not needed by the first proof (a new decoder, nothing relinked); the packed run showed pre-copy data reads in `0x5b000` to `0xdd000`, see 7a |
| 3 | What follows the PROM's RAM copy, so whether the RAM image can be longer than the stock image | the PROM's memory map in the specs; the packed run |
| 4 | The erase unit of the fitted flash part, and the time of a full 14-sector reflash | the part's data sheet or the PROM's flash routine read in full |
| 5 | Whether RAM beyond the early-stack region is usable for decoder state before the copy | answered for the first proof by not needing it: the model sits in the destination, in the space the gzip stream takes last |
| 6 | The size of a rebuilt base I/O monitor. The little-endian half carries its own (the owner's answer of 2026-11-27), so the limit is the 22 percent growth of the compressed pair that [dual-boot-image](dual-boot-image.md#10-next-steps) computes, not the 389,000 bytes above | the slice 7 capture and the rebuild |
| 7 | Whether the little-endian CPU's fetch from flash reaches the little-endian firmware in place (chain-load risk 2) | the QEMU lane change, then hardware |

Sources read: [authentic-firmware](authentic-firmware.md) section 11.3, [chain-load](chain-load.md), [prom notebook](../notebooks/prom.md), `origint/prom` (`functions.txt`, `pre_copy.txt`, `modmap.py`), `crates/nodeflash`, spec-ip27prom-c and -m. No IRIX source, leaked Windows source or WRK was opened.
