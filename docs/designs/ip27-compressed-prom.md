# The rebuilt, compressed IP27 PROM

Status: design, 2026-11-26. Nothing here is built: no decoder, no packed image, no new layout. It serves the Origin 200 and Origin 2000 (IP27 software platform, PROM 6.156, R10000), and the Origin 2000's base I/O PROM later. Sizes marked "measured" are from files in this repository or the notes it cites; sizes marked "estimate" are arithmetic on those or a planning figure. Not independently reviewed. Ratings are the six of QEMU's SGI manual pages.

## 1. Why it exists

The two-firmware model ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), [chain-load](chain-load.md)) keeps SGI's big-endian PROM and our little-endian NT console in one flash, with a start-up block in front. The IP35 family has 620,888 free bytes and fits today. The IP27 code area is 14 sectors of 64 KiB (917,504 bytes), SGI's 6.156 payload is 908,752 and **8,752 bytes are free**. The console is 72,932 bytes and the stock-sector copy ([D-0032](../decisions/D-0032-flash-erase-safety.md)) 65,536. Neither fits beside SGI's image as it is stored, so the image has to be stored smaller. That is the whole job of this PROM: same behaviour, less flash.

Two things are different from the dual-image of the old [D-0021](../decisions/D-0021-one-image-dual-boot.md). There is no little-endian build of SGI's PROM, because the little-endian side is the NT console. And the big-endian side keeps the nested base I/O monitor, because it is SGI's PROM in full.

## 2. What must fit

| Piece | Size | Source |
|---|---|---|
| Start-up block: five-doubleword template at `0x8` and the stub | under 256 bytes (stub 120, template 40) | measured: chain-load section 3.3, `nodeflash` |
| Pre-copy code of SGI's PROM, kept uncompressed: it brings up memory before anything can be expanded | 32,756 bytes in 120 functions (11.3 of authentic-firmware); this tree's `pre_copy.txt` and `functions.txt` give 118 functions, 32,328 bytes, all below flash `0x5aee4` | measured |
| The decoder, in the same uncompressed region | no figure | not measured; planning figure 8,192 bytes (estimate) |
| The PROM's post-copy code and data, compressed: SGI's bytes, or our rebuild where a function is rebuilt | body 564,153 raw; 255,500 deflated, 199,698 LZMA | measured, authentic-firmware section 11.3 (the body is everything but the monitor stream, so it may include part of the pre-copy code; adding both can only overcount) |
| The nested base I/O monitor | 344,599 bytes as SGI's gzip stream; its ELF is 741,486 raw, 342,425 deflated, 268,458 LZMA | measured |
| Our NT console, `ntarc`'s Origin 200 stage, uncompressed | 72,932 bytes | measured, chain-load section 3.3 |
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

The two codec rows use the same pieces. "Free" is 917,504 minus the sum. The sums are arithmetic on the measured pieces and two estimates, the LZMA decoder (8,192) and the start-up block's rounding.

| Layout | Start-up block | Pre-copy code | Decoder | Body | Monitor | Console | Sum | Free | Free with a 65,536-byte sector copy kept |
|---|---|---|---|---|---|---|---|---|---|
| Deflate, the monitor's stock gzip stream untouched | 256 | 32,756 | 5,700 (the size of SGI's own inflater, measured; a new one is assumed similar) | 255,500 | 344,599 | 72,932 | 711,743 | 205,761 | 140,225 |
| LZMA, the monitor recompressed from its ELF | 256 | 32,756 | 8,192 (estimate) | 199,698 | 268,458 | 72,932 | 582,292 | 335,212 | 269,676 |

So **the compressed layout fits with either codec, with 205,761 bytes free on deflate and 335,212 on LZMA (estimates)**. This is a different answer from the old dual-image table, where deflate missed by 7,277 bytes: that layout also carried a little-endian build of the PROM, which the NT console replaces. The totals of the old table cannot be rebuilt to the byte from their parts (they differ by 3 to 5 KB), so this table is built from the parts only.

What the margin has to cover, none of it measured: the Rust rebuild's growth over SGI's code, the decoder, the stock-sector copy if the owner wants one in flash, and the **rebuilt base I/O PROM**: with the stock copy kept, a rebuilt monitor can grow to about 485,000 bytes deflated (344,599 plus 140,225) or about 538,000 LZMA (268,458 plus 269,676) before the code area is full (estimates). These figures are what [the base I/O step](#6-order-of-work) must check first.

Not in the budget: any boot badge (about 2.2 KB on the Indy, prom-rebuilds) and the 4 KiB record page the stub reads.

## 5. Compression and the decoder

**Codec.** LZMA, as the owner asked ([D-0021](../decisions/D-0021-one-image-dual-boot.md): "LZMA or better"). It saves 76,141 bytes on the monitor against SGI's gzip stream (344,599 to 268,458) and 55,802 on the body (255,500 to 199,698), measured. The budget above does not need it to fit, and deflate costs less code: SGI's own inflater is five of the 30 functions slice 6 still leaves unrebuilt, and the PROM already uses it for the monitor. The first proof can therefore use deflate and swap the codec later without changing the layout. "Or better" is not measured here: a MIPS branch-converter filter in front of LZMA is a known technique that could help code, and no figure for it is held.

**Decoder size.** Not measured. A no-std Rust LZMA decoder is a few KB (the 8,192 above is a planning figure, an estimate). The decoder runs before anything is expanded, so it sits in the uncompressed region with the pre-copy code and counts against it.

**Where it runs.** In memory, after memory is up, in the step the PROM already has: the copy of its own image to RAM (`Copying PROM code to memory`, the call at `0x55738`; the RAM copy takes flash below `0xdde00`, length word at `0xdd700`, spec-ip27prom-m). The decoder replaces that copy, so the PROM keeps running from a RAM image that is byte for byte the image it runs today, and the existing check "the RAM copy equals the image" is the test. The decoder's output is its own dictionary, so no window is needed beyond the destination. Its state is the LZMA probability table: 5,228 bytes at the smallest setting (no literal context) and 15,980 at the common one (three literal bits), by the format's constants (estimate). That fits the 32 KiB cache-as-RAM region the PROM already sets up at physical `0x100000` as its early stack (observed once at reset, spec-ip27prom-c), so the decoder needs no RAM before the PROM's own memory bring-up has finished. Nothing needs a decoder earlier than the copy. The nested monitor is expanded where the PROM expands it today (`Loading BASEIO prom`); with LZMA that call changes decoder, with deflate it does not.

**The console is not compressed.** It runs in place from flash: the start-up block's little-endian arm jumps to the stub, the stub enters the console. `ntarc`'s IP27 stage already runs from flash at the reset vector on the proving path, so no decoder is on the little-endian path. A link address for a flash offset other than the reset vector is new and not proven.

**Pre-copy code stays where it runs.** All of it lies below `0x5aee4`, so flash `0x5aee4` to `0xdffff` is 545,052 contiguous bytes, which holds the console (72,932) and the LZMA body and monitor (468,156), 541,088 together, with 3,964 bytes to spare and no room for the decoder or the start-up block in it. That is a layout constraint, not an answer. Either the compressed pieces are chunked into the holes between the pre-copy functions (there are 340,124 bytes of holes below `0x5aee4`: 372,452 minus 32,328, arithmetic), or the pre-copy functions are relinked together. Every pre-copy function is already rebuilt (slices banner and 2 report no unrebuilt function), but some are hand assembly byte for byte equal to SGI's, and whether their jumps relink is not shown.

**What the install needs from the user's side.** No SGI image is in the repository. The packed image is made on the user's host from their own 6.156 payload by `tools/pack`, as the hybrid images are today, and the shim refuses to erase unless the payload in the node's flash hashes to the source the pack used. SGI's bytes that are not rebuilt stay as bytes inside the compressed body, so **the compressed layout does not wait for a standalone, fully rebuilt PROM**.

**The stock copy.** On the IP35 family a copy of SGI's sector 0 lives in the flash tail. On the IP27 it cannot: the whole compressed layout replaces SGI's, so SGI's sector 0 alone would not restore anything, and a copy of the whole stock image (908,752 bytes, or about 468,000 compressed) does not fit beside ours. On the IP27 `restore` therefore needs the copy of the whole stock payload that the installer saves on the install disk and reads back before the first erase. The owner can overrule this: keeping a 65,536-byte sector copy in flash is affordable (section 4), it just does not give a way back to SGI's PROM by itself.

## 6. Order of work

The IP27 rebuild plan ([prom-rebuilds](../plans/prom-rebuilds.md)) stands, with the compressed layout as a packaging step beside it, not behind it.

1. **Slice 6's unrebuilt functions.** `modmap.py --unrebuilt s6` on this tree lists 30 functions in 11 runs, 23,436 bytes: the five inflate routines (`0x28a48`, `0x28f78`, `0x298b4`, `0x29f70`, `0x2a220`, 5,700 bytes), the I2C write path (`0x3958c`, `0x3a3a4`, `0x3a64c`, `0x3a7dc`), `0x47c9c` (8 functions, 6,552 bytes), `0x4966c` (11 functions, 6,412 bytes), `0x4afd0` (536) and `0x4bccc` (2,384 bytes, a 992-byte frame, about forty callees). The owner counts 31; the notebook counts `0x4bccc` in slice 5's list as well as slice 6's, which is the likely difference (not confirmed). The inflate routines come first because the packed layout and the monitor both use a decoder. Each function follows the pipeline of [prom-rust-pipeline](prom-rust-pipeline.md): spec in our words, Rust, the harness, the stock comparison.
2. **The packed layout, on a hybrid.** In parallel with step 1: a `tools/pack` step that keeps the pre-copy code, adds the decoder and the compressed body, and a decode that replaces the RAM copy. The proof is section 7. It needs no new rebuilt function. It also removes the flash limit that holds back the overflow machinery, if the RAM beyond the image is free for a longer image (not known: what follows the PROM's RAM copy is unread).
3. **A standalone image** with none of SGI's bytes (every function rebuilt, including the unexecuted ones: `functions.txt` lists 1,266 functions and the stock run's slice 6 executes 433). Wanted for the rebuild's own goal (D-0026, G3). The Alpha-style install does not depend on it.
4. **The base I/O (IO6) PROM** (ruling 13: after the CPU PROM): capture slice 7 from `Loading BASEIO prom ..... DONE` to its `Option?` (about 38 million records), and check the size budget in section 4 before writing code. It keeps SGI's monitor in the big-endian half and is a second image in the monitor's slot.
5. **First install on a machine**: the full reflash of the code area, one node at a time on a two-node machine, after the proofs above and the sweep of [D-0032](../decisions/D-0032-flash-erase-safety.md) over the longer window. Until then the RAM-staging route proves the little-endian side only.

The little-endian build of the PROM ([prom-rebuilds](../plans/prom-rebuilds.md), "then the little-endian build") is no longer a step for these machines.

## 7. The smallest first proof

On QEMU `origin200` with the user's 6.156 payload and an earlier change's replay, no hardware, no flash write:

1. Pack a hybrid image that keeps the pre-copy functions in place, stores everything else as one deflate stream in the free flash, and replaces the copy step with a decode into the same RAM address.
2. Show the RAM copy equals the stock image byte for byte, which the harness already checks, and that slices 2 to 6 compare identical to the stock captures (requests, RAM stores, console to `Loading BASEIO prom ..... DONE`). The comparer needs no change.
3. Record the free flash that results, and the decoder's size when it is a built object, to replace the estimates in section 4.

It needs: a decoder in the pre-copy region (Rust, new), the answer to whether the five inflate routines can run from flash before the copy or a new inflater is written, and a pack step. A second, cheaper proof does not need the compressed PROM at all: on the Origin 300 (`origin300-prom-desktop`) the round trip IRIX to NT to IRIX to NT in one run, with the installed image rewritten on the way back and the power-loss sweep of `nodeflash` extended to it. That proves the switch of [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md) on the machine that already has the room.

## 8. Unknowns

| # | Unknown | What settles it |
|---|---|---|
| 1 | The decoder's built size, and the compressed size of the finished Rust rebuild | build the decoder; pack the finished image |
| 2 | Whether the pre-copy functions relink (some are hand assembly equal to SGI's bytes) and whether SGI's inflate routines run from flash before the copy | the packed hybrid's QEMU run |
| 3 | What follows the PROM's RAM copy, so whether the RAM image can be longer than the stock image | the PROM's memory map in the specs; the packed run |
| 4 | The erase unit of the fitted flash part, and the time of a full 14-sector reflash | the part's data sheet or the PROM's flash routine read in full |
| 5 | Whether RAM beyond the early-stack region is usable for decoder state before the copy; nothing here relies on it | the packed run |
| 6 | The size of a rebuilt base I/O monitor against the 485,000 to 538,000 byte limit | the slice 7 capture and the rebuild |
| 7 | Whether the little-endian CPU's fetch from flash reaches the console in place (chain-load risk 2) | the QEMU lane change, then hardware |

Sources read: [authentic-firmware](authentic-firmware.md) section 11.3, [chain-load](chain-load.md), [prom notebook](../notebooks/prom.md), `origint/prom` (`functions.txt`, `pre_copy.txt`, `modmap.py`), `crates/nodeflash`, spec-ip27prom-c and -m. No IRIX source, leaked Windows source or WRK was opened.
