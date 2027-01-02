# The dual-boot image: both builds of SGI's PROM in one flash

Status: design and measurements ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), second amendment). The O2 is built into a dual image and booted both ways ([section 12](#12-the-o2-prototype-measured)), and the Indy's early code is measured ([section 2.7](#27-the-indys-early-code-measured-2026-11-29)); every other machine is still arithmetic. It answers one question for every machine: can one flash hold SGI's PROM built big-endian (identical to stock, boots IRIX) and built little-endian (every SGI feature plus the ARC library for NT), with the same capabilities on both sides, by compression, sharing and build choices alone? The earlier answer for the Origin 200 and 2000 was no by about 148,000 bytes ([ip27-compressed-prom](ip27-compressed-prom.md#4-the-budget)). Not independently reviewed.

"Measured" means a number from a file in hand: SGI's stock images (IP27 6.156 with its nested base I/O monitor, the BaseIO-card `io6prom.img` 6.156, IP35 6.210, IP24 5.3 Rev B10, IP22 5.3 Rev E, IP30 4.17, IP32 4.18) and our O2 builds of shoji `main` `03283e8e` (the firmware segment big-endian at -Os and at -Oz, little-endian at -Oz, little-endian with `nt-arc`, `sloader`, `post1`, the ARC layers `ntarc o2prom` and `ntarc ip27chain`). "Estimate" means arithmetic on measured pieces, with the assumption named, or a figure from outside the repository, with its source. `tools/pack/codecs.py` makes every codec and pairing number below, `size` and `pair` are its two commands.

Read against chips `c09ef8ec`, the IP27 PROM Technical Reference 108-0170-001 and the NEC VR10000/VR12000 User's Manual U10278EJ4V0UM. No IRIX source, leaked Windows source or WRK was opened.

## 0. What the owner decided on 2026-11-27

The owner's review set seven rules, recorded in [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md#amendment-2026-11-27-second-review-of-the-dual-boot-image).

1. **No MIPS interpreter.** The little-endian monitor is compiled from our own rebuild. The IP27 base I/O (IO6) monitor rebuild is the next IP27 PROM job. A byte-order-neutral bytecode for the monitor's logic is to be evaluated, not assumed ([section 6](#6-a-bytecode-monitor-the-elite-option)).
2. **The base I/O card's flash is not spare space.** Its flash operations must work from both modes, and nothing of ours is stored on it ([section 3.2](#32-the-base-io-card)).
3. **Our bytes.** Once the monitor is rebuilt it is ours, stored and compressed however we like ([section 4](#4-whose-bytes-they-are)).
4. **The Indy fits without a larger part**, by keeping only its minimal early code raw in flash.
5. **Any space technique is allowed.** [Section 5](#5-space-techniques-ranked) ranks them.
6. **No visible decode delay** ([section 7](#7-no-visible-decode-delay)).
7. **No dropping code the machine never runs**, for now.

## 1. The answer, per machine

Every machine fits without a larger part and without an interpreter. The Origin 200 and 2000 fit only when both halves are built alike, or when the techniques of section 5 find the last 4 KB. "Free" is the part's code area minus everything stored. Three columns give the little-endian half's cost against the big-endian half, because that one ratio decides the IP27: *r* is what the little-endian code costs, compressed in the same LZMA stream right after the big-endian code, divided by what it costs alone ([section 2.4](#24-sharing-code-between-the-halves)).

- *r* = 1.00: nothing shared, for example while the big-endian half is still SGI's compiled bytes and the little-endian half is our Rust.
- *r* = 0.79: both halves are our Rust, built at different optimisation levels (measured on the O2 as built today: -Os big-endian, -Oz little-endian).
- *r* = 0.59: both halves are our Rust, built at the same level (measured on the O2 with both at -Oz).

| Machine | Code area | Layout | Free, *r* = 1.00 | Free, *r* = 0.79 | Free, *r* = 0.59 |
|---|---|---|---|---|---|
| Origin 200, Origin 2000, Onyx2 (IP27), base I/O monitor still SGI's gzip stream | 917,504 | both halves in one LZMA stream, all in node flash, the monitor's gzip regenerated at unpack | **-101,863** (no) | **-3,939** (no) | **87,211** |
| The same once the base I/O monitor is rebuilt (our bytes, no regenerator) | 917,504 | as above, 6,000 bytes less | **-95,863** (no) | **2,061** (no margin) | **93,211** |
| Origin 300, 350, Fuel, Tezro (IP35) | 2,097,152 (IRIX flasher limit) | both halves compressed, gzip regenerated, plus the record page and the stock-sector copy | 466,111 | 623,004 | 769,045 |
| O2 (IP32) | 524,288 | both firmware segments compressed, the loaders raw | 191,496 | 212,804 | 232,638, **measured 222,596 with both at -Oz** ([section 12](#12-the-o2-prototype-measured)) |
| Indy (IP24) | 524,288 | both builds compressed, each half's early code raw (8,736 bytes a half, measured, [section 2.7](#27-the-indys-early-code-measured-2026-11-29)) | **-11,825** (no) | **40,798** | 90,915 |
| Indigo2 (IP22) | 524,288 | as the Indy, with the Indy's measured early-code figure (estimate: the IP22's own is not captured) | 70,104 | 113,854 | 155,520 |
| Octane (IP30) | unknown part, up to 4 MiB | 2 MiB or more: both builds uncompressed, the big-endian one in place, 1,924,997 bytes. 1 MiB: both compressed, 666,108 | depends on the part | | |

The O2 row is measured end to end ([section 12](#12-the-o2-prototype-measured)); its decoder is built, 3,620 and 3,952 bytes against the 5,208 and 5,916 estimated. Every other row is an estimate on measured pieces, and the sums follow. Three readings:

- **The IP27 needs the halves built alike.** It breaks even at *r* = 0.79 and has 87,211 to 93,211 bytes free at 0.59. Both halves are one source, so 0.59 is the target, but it holds only for functions both halves compile from the same Rust. Functions the big-endian half keeps as SGI's instruction sequences in assembly (30 of the 433 that slice 6 runs, 23,436 bytes) share nothing with a little-endian compilation. What share of the finished rebuild that is, is not known ([section 11](#11-unknowns-and-what-settles-them)).
- **The Origin 2000 is the Origin 200's row.** With the monitor in node flash the Origin 2000's number is the Origin 200's.
- **The Indy fits at *r* of 0.79 or below, not at 1.00.** It needs both halves to be our rebuild, which the Indy's is not yet (30 of the 135 functions slice 1 runs are unrebuilt, and the rest of the PROM is not started). Its early code is measured from a stock capture ([section 2.7](#27-the-indys-early-code-measured-2026-11-29)): 8,736 bytes a half. Both halves built alike (*r* up to 0.95) fit; SGI's bytes beside a little-endian rebuild (*r* = 1.00) are 11,825 over.

### 1.1 The sums

Pieces in bytes. Measured unless marked. The little-endian piece estimates scale the big-endian ones by the O2's measured growth (1.136 raw, 1.065 compressed) and by *r*.

| Piece | IP27 | IP35 |
|---|---|---|
| Start-up block | 256 | 256 |
| Big-endian pre-memory code, raw | 32,756 | 32,756 (estimate: the IP27 figure) |
| Big-endian unpacker | 5,208 | 5,208 |
| gzip regenerator, until the monitor is rebuilt | 6,000 (estimate) | 6,000 (estimate) |
| Big-endian CPU PROM and monitor, one LZMA stream (lc 1, lp 2, pb 2) | 435,916 | 698,423 |
| **Big-endian half** | **480,136** | **742,643** |
| Little-endian pre-memory code, raw | 37,210 (estimate) | 37,210 (estimate) |
| Little-endian unpacker | 5,916 (estimate) | 5,916 (estimate) |
| Little-endian CPU PROM and monitor, after the big-endian stream | 464,251 x *r* (estimate) | 743,820 x *r* (estimate) |
| ARC library | 31,912 (the whole Origin 200 stage, the O2's library is 20,451) | 31,912 |
| IP35 only: record page and stock-sector copy ([D-0032](../decisions/D-0032-flash-erase-safety.md)) | | 69,632 |

The O2 sums are `sloader` 16,384 and `post1` 19,780 raw, the firmware's code 98,315 and data 29,271, an unpacker of 5,208 (estimate) on the big-endian side. On the little-endian side they are `sloader` 10,432, `post1` 19,780, the unpacker, code after the big-endian code (101,007 x *r*: 79,699 as built and 59,865 at -Oz, both measured), data after the big-endian data (5,028) and the layer (20,451). Add 1,928 of `env` and `version`.

The Indy and Indigo2 sums are the whole stock image compressed (237,814 and 198,139), the unpacker, the same again scaled by 1.065 x *r*, the ARC layer, and then each half's early code taken out of the compressed stream and stored raw: 8,736 bytes big-endian (measured on the IP24, [section 2.7](#27-the-indys-early-code-measured-2026-11-29)) and 1.136 times that little-endian (estimate), less the share of the stream those bytes took (2,522 measured, and 1.065 times that little-endian). That penalty is 13,452 to 14,553 bytes on the IP24 across the three ratios (it was 40,662 to 47,377 with slice 1's 33,904 bytes).

## 2. Measurements

### 2.1 Codecs

Compressed sizes in bytes. LZMA is raw LZMA1 at preset 9e with a dictionary as large as the input. "lzma best" searches literal-context bits (lc), literal-position bits (lp) and position bits (pb); the decoder we have fixes lc 3, lp 0, pb 2 (`ip27/prom/unpack`), and changing them is a small change to it. "+branch" is LZMA after a BCJ-style filter that turns every PC-relative branch offset into an absolute word target.

| Piece | Raw | LZ4 HC | Deflate 9 | zstd 22 | Brotli 11 | LZMA 3,0,2 | LZMA best | LZMA +branch |
|---|---|---|---|---|---|---|---|---|
| IP27 CPU PROM below the monitor stream (`0x0`-`0x5b000`) | 372,736 | 226,165 | 195,854 | 177,111 | 165,267 | 154,068 | 150,622 (1,2,2) | 154,720 |
| IP27 CPU PROM body, all but the monitor stream | 564,153 | | | | | 199,670 | 196,922 (1,2,2) | |
| IP27 base I/O monitor, nested copy (ELF) | 741,486 | 395,301 | 342,419 | 304,222 | 285,064 | 268,418 | 263,916 (1,2,2) | 277,984 |
| IP27 base I/O monitor, BaseIO card copy (`io6prom.img` segment) | 773,406 | 414,934 | 360,182 | 319,695 | 300,141 | 282,063 | 277,678 (1,2,2) | 292,931 |
| IP35 CPU PROM code (`0x400`-`0x8bbb0`) | 571,312 | 316,359 | 270,990 | 243,644 | 228,396 | 214,418 | 211,112 (1,2,2) | 220,220 |
| IP35 CPU PROM data (`0x12be48`-`0x1686a8`) | 247,904 | 61,357 | 48,205 | 33,329 | 30,030 | 27,125 | 27,125 (3,0,2) | 35,905 |
| IP35 base I/O monitor (ELF) | 1,468,990 | 760,556 | 654,650 | 578,925 | 544,334 | 510,021 | 502,847 (1,2,2) | 536,391 |
| O2 firmware code, big-endian -Os | 294,912 | 149,667 | 130,833 | 115,817 | 108,533 | 100,339 | 98,315 (1,2,2) | 102,286 |
| O2 firmware code, little-endian -Oz | 294,912 | 148,390 | 130,212 | 115,932 | 106,907 | 101,007 | 98,877 (1,2,2) | 101,980 |
| O2 firmware data (`.rodata`, `.data`), big-endian | 78,935 | 42,511 | 34,655 | 32,197 | 29,822 | 29,342 | 29,271 (0,0,2) | 31,491 |
| ARC layer, O2 (`devarc o2prom`) | 46,796 | 30,575 | 25,036 | 23,384 | 22,108 | 20,890 | 20,451 (0,2,2) | 20,982 |
| ARC stage, Origin 200 (`devarc ip27chain`, the whole stage, an upper bound on the library) | 72,932 | 46,811 | 38,946 | 36,314 | 34,107 | 32,372 | 31,912 (1,2,2) | 32,737 |
| IP24 5.3 Rev B10, whole part | 524,288 | 331,539 | 285,858 | 264,277 | 248,377 | 238,336 | 237,814 (1,2,2) | 249,002 |
| IP22 5.3 Rev E, whole part | 524,288 | 295,744 | 251,431 | 227,355 | 211,058 | 199,316 | 198,139 (1,2,2) | 210,239 |
| IP30 4.17 | 879,312 | 488,133 | 416,909 | 343,064 | 321,902 | 303,621 | 301,750 (1,2,2) | 321,741 |

What it says:

- **LZMA wins everywhere**, Brotli is 2 to 11 percent larger, zstd 10 to 23 percent, deflate 18 to 78 percent, LZ4 39 to 126 percent. LZ4 decodes fastest, but the decode runs once per boot (section 2.6).
- **lc 1, lp 2, pb 2 saves 1.4 to 2.2 percent on code**: 4,502 bytes on the IP27 monitor, 2,748 on its body, 7,174 on the IP35 monitor (measured). lp 2 tells the coder that literals sit in four-byte instructions.
- **A MIPS branch filter makes code larger**, by 3 to 7 percent on code and more on data. A BCJ filter helps x86 because a call's offset depends on where the call is; MIPS `jal` already holds an absolute target, so calls to one function repeat already, and converting the short local branch offsets destroys the repetition of loop shapes that LZMA was exploiting. Python's liblzma binding offers branch filters for x86, PowerPC, IA-64, ARM, Thumb and SPARC, none for MIPS. Measured, rejected.
- **The CPU PROM and its monitor share content**: the IP27 body and monitor in one LZMA stream take 435,916 bytes against 460,838 apart (24,922 saved); the IP35's take 698,423 against 741,713 (43,290 saved). Measured.

### 2.2 SGI's gzip streams can be regenerated exactly

The first packed proof stored the IP27 monitor as SGI's 344,599-byte gzip stream, because the PROM inflates that stream from its RAM copy and the copy must equal the image. GNU gzip 1.14 at level 6 reproduces both nested streams byte for byte after the ten-byte header: the IP27 6.156 stream (344,599 bytes) and the IP35 6.210 stream (656,023 bytes), measured. zlib at any level does not (it diverges at byte 82). So the image can store the monitor as LZMA of its ELF, 263,916 bytes, and the unpacker rebuilds SGI's stream with a deflater that makes gzip's choices at level 6, plus the stored header. That saves 80,683 bytes on the IP27 big-endian half and 153,176 on the IP35's (measured sizes), keeps the RAM copy equal to the image, and costs a deflater in the unpacker (not built; planning figure 6,000 bytes, estimate) and its run time (section 2.6). This is the interim trick. Once the monitor is rebuilt there is no gzip stream to match ([section 4](#4-whose-bytes-they-are)).

**Built (2026-12-19).** `ip27/prom/unpack` carries the deflater (`deflate.rs`, 11,584 bytes in the idle run at flash `0x5f700`, with 6,180 bytes of decoder and driver at `0x5b200`). It reproduces `gzip -6 FILE` for every input tried (a host test against the gzip binary: sizes around each window end, noise, text, code-like and zero data, and SGI's monitor, whose stream it rebuilds exactly). Two gzip details are not in the algorithm's description (both confirmed against gzip's published source): it searches for no match once the string is past the window's last 262 bytes, which only shows when the input ends there, and it zeroes the two bytes past the input at the end. The monitor is not decoded into one flat buffer, because no RAM beyond the image is known to be free: its LZMA stream is made with a 128 KiB dictionary (273,512 bytes where the 1 MiB dictionary gives 268,418) and decoded through a ring, and the deflater takes its input from the ring as it fills. The ring, the deflater's 303 KB of window, chains and block buffers and the model all sit in the RAM of the image's own first 482,816 bytes, which the image fills after the gzip stream is rebuilt. On the stock payload the unpacker rebuilds the copy exactly in Unicorn, and the idle flash is 189,115 bytes where the raw stream leaves 118,038 with the same unpacker (130,505 with the old one).

**The dual image still does not fit with it.** Both halves best case (the little-endian half the big-endian one with every word reversed, the little-endian monitor the big-endian ELF), measured by appending them to the streams as `ip27dual.py` does, cost 424,509 bytes against 189,115 idle: the little-endian low image (`0` to `0x5b000` and the rest below the monitor, 482,816 bytes) costs 155,186 because the big-endian copy of the first 372,736 of them is raw in flash and not in the coder's dictionary, and the monitor costs 269,323 because its stream starts after the big-endian monitor's in a different stream. Sharing the big-endian monitor as a dictionary would need the little-endian side to hold all 741,486 bytes of it flat, which needs RAM beyond the image; what follows the PROM's copy is still unread (unknown 3 of [ip27-compressed-prom](ip27-compressed-prom.md#8-unknowns)).

### 2.3 What is byte-order-neutral

Strings, bitmaps, fonts, help text, the boot art and SGI's byte tables read the same in either order; words, pointers and code do not.

| Image | Raw | NUL-terminated printable strings of 6 bytes or more | Those strings alone, xz |
|---|---|---|---|
| IP27 CPU PROM, no monitor | 564,153 | 91,518 (16.2%) | 28,308 |
| IP27 monitor | 741,486 | 91,982 (12.4%) | 28,416 |
| IP35 CPU PROM | 820,240 | 115,961 (14.1%) | 33,692 |
| IP35 monitor | 1,468,990 | 168,963 (11.5%) | 49,396 |
| O2 firmware, big-endian | 377,543 | 24,767 (6.6%) | 10,344 |

On the O2's data sections (`.rodata` and `.data`, 78,935 bytes, much of it SGI's bitmaps the build copies in) the little-endian build costs **5,028 bytes** given the big-endian build, against 29,487 alone: 83 percent of the data is shared (measured). Stored as is, not word-swapped; swapping it makes it cost 29,394. So neutral data should be stored once, and the way to do that is not a separate table of shared data but section 2.4's single stream, which finds it without being told.

### 2.4 Sharing code between the halves

`codecs.py pair` compresses the big-endian piece, then the pair in one stream, and reports the difference: the cost of the little-endian piece once the big-endian one is stored. The little-endian code is word-swapped first, so each instruction is the same four bytes as its big-endian twin.

| Pair (big-endian base, little-endian other) | Other alone | Other after base, as is | After base, code word-swapped | zstd `--patch-from`, swapped |
|---|---|---|---|---|
| O2 firmware code, -Os against -Oz (as built today) | 101,007 | 100,461 | **79,699** (*r* = 0.79) | 94,228 |
| O2 firmware code, both -Oz | 101,007 | 100,506 | **59,865** (*r* = 0.59) | 72,272 |
| O2 firmware data | 29,487 | **5,028** | 29,394 | 5,732 (as is) |
| O2 little-endian firmware against the same with `nt-arc` | 102,656 | 18,951 | | |
| IP27 monitor: the nested copy against the BaseIO card's copy, two SGI builds in one order | 282,063 | **80,323** | | 98,112 (as is) |

Read together: two builds of one source in one byte order share 72 percent (the SGI pair); two builds of one source in opposite orders share 41 percent at the same optimisation level and 21 percent across levels; code stored without the word swap shares nothing. The little-endian build is also bigger: at -Oz its code is 281,580 bytes against the big-endian 247,872 (1.136 raw, 1.065 compressed), because every bus word and SGI table is reversed in software (`hw.rs`, `be.rs`). The reversals are also what keeps the two builds from sharing more.

The mechanism is simple and keeps the big-endian side stock: **one LZMA stream with two stop points**. The big-endian body comes first; the big-endian unpacker decodes that prefix and stops, exactly as today. The little-endian unpacker decodes the prefix into scratch RAM as its dictionary, carries on into the little-endian suffix, and swaps the code words back. A zstd dictionary trained on one half is the same idea done less well (the `--patch-from` column, 18 to 21 percent larger).

The ratio applies only to code compiled the same way. While the IP27 big-endian half keeps SGI's compiled bytes, *r* is about 1 for code (estimate: the unswapped column above shows that unlike instruction streams share nothing), and only identical strings and tables share, worth up to the 56,724 bytes of the IP27 strings (estimate). Code that the big-endian half keeps as SGI's instruction sequences in assembly, because its stack stores are compared, shares nothing with a little-endian compilation of the same function even after the rebuild. The little-endian half also has to decode the whole big-endian prefix before it can start on its own suffix, which [section 7](#7-no-visible-decode-delay) counts.

### 2.5 One copy of code for both orders

A CPU of either order reads the same flash bytes as different instructions, so code cannot be stored once and run natively by both, apart from a few hand-built words such as the start-up block's template ([chain-load](chain-load.md#32-the-dual-order-boot-block)).

| Option | Can it work | Bytes saved on the IP27 | Cost |
|---|---|---|---|
| Endian-neutral code, compiled once and patched per order after decompression | No as stated: every load and store of a word or doubleword narrower or wider than its data, every byte access to a word table and every instruction word differ by order, so the "patch" is a second compilation. Section 2.4's swap-and-delta is what this idea becomes | | |
| One copy with byte-swapped loads at the boundaries | It is what the O2 little-endian build already does, inside the code, and it makes the code 13.6 percent larger. A copy shared by both orders would need the big-endian side to swap too, which changes its instruction stream from stock | | Breaks stock identity |
| Run the monitor in user mode with Status RE set | RE inverts byte order in User mode only (U10278EJ4V0UM p. 221, established). The monitor runs in kernel mode at kernel addresses (`0xc000000011c00000`) and uses CP0 and cache operations, so in user mode every fetch traps. That is an interpreter with extra steps | | |
| Run the monitor in big-endian and switch order at reset to reach it | The order changes only at a cold reset and the way back to big-endian is a sector erase ([D-0032](../decisions/D-0032-flash-erase-safety.md)), so every visit to the menu would cost an erase and a full boot (1,071 million model instructions to the CPU PROM's last line on the IP27). A soft reset keeps the old order (established, chips `f6323416`). This is the existing switch, not a way to share | the whole monitor | One erase and a full boot per menu visit. Rejected |

The owner ruled out the one option that did work, a MIPS interpreter in the little-endian PROM running SGI's big-endian monitor bytes, on 2026-11-27: the little-endian side's menus are a compilation of our own rebuild. A bytecode monitor, the idea that remains, is [section 6](#6-a-bytecode-monitor-the-elite-option).

### 2.6 Decoders, RAM and start-up time

| Codec | Decoder code | Decoder RAM | Speed |
|---|---|---|---|
| LZMA | 5,208 bytes, built (`ip27/prom/unpack`) | 15,980 bytes of model at lc 3 lp 0 and at lc 1 lp 2 (by the format's constants: 1,846 + 0x300 << (lc + lp) probabilities of two bytes) | the first proof added 18.1 million instructions for 187,881 decoded bytes plus about 720 KB copied, so at most 96 per output byte (measured, upper bound) |
| gzip-6 regeneration (section 2.2) | 11,584 bytes with its driver 6,180 (built, `ip27/prom/unpack`) | window, chains and block buffers 303 KB, a 128 KiB ring and the model, in the image's own RAM (measured) | about 2 seconds of host time for the stock payload in Unicorn (not model instructions) |
| deflate | SGI's own inflater is 5,700 bytes (five routines, measured) | 32 KiB window | faster than LZMA, not measured here |
| zstd | not built; a minimal decoder is tens of KB (estimate) | its window | |
| LZ4 | under 1 KB (estimate) | none beyond the output | fastest, but 39 to 126 percent larger output than LZMA |

The decode time of each half, and the budget it has to meet, are [section 7](#7-no-visible-decode-delay). Where the 741 KB monitor ELF waits before it is deflated back into the image is unknown (the RAM beyond the PROM's copy is unread, [ip27-compressed-prom](ip27-compressed-prom.md#8-unknowns) unknown 3). Its own load address `0x11c00000` is a candidate.

### 2.7 The Indy's early code, measured (2026-11-29)

The Indy row used slice 1's 33,904 bytes as the code that stays raw, which counts every function the capture ran up to the first console line. Only the code that runs before main RAM is usable has to be raw: the rest can be unpacked to RAM and run there. This section finds that point in a capture of the stock PROM and measures what stays.

**Inputs.** IP24 5.3 Rev B10, sha256 `333a0b2e...`. iris `land/prom-trace` `a2d7e3c84` (tree `09b0352c`), built with `--features ci_clock` and no `developer`, so the interpreter runs. The capture is the README command (`--ram --tb`, stop text `Running power-on diagnostics...`) run through `tools/bootslot/bootslot`: 129,885 records, 202,224,323 instructions, trace sha256 `9097543f...`, the same as the 2026-11-26 capture.  Evidence: [capture](../notebooks/windy/indy-preram/capture.txt), [analysis output](../notebooks/windy/indy-preram/report.txt). `tools/pack/preram.py` makes every number below (LZMA at lc 1, lp 2, pb 2, through `codecs.py`); no trace and no image byte is committed.

**Where RAM becomes usable.** Records 1 to 371 are flash, device and CP0 accesses. The PROM then tests memory: 2,288 stores and 16,512 reads at physical `0x20000000` and above (records 372 to 33,940, each store read back at once), then an aliasing probe of `0x08000000` (records 33,987 to 34,041). It writes the memory controller (records 34,044 to 34,057), clears the cache tags (the first cache operation is record 34,060, the last 34,068) and returns from the memory set-up. At record 34,078 (instruction 126,938 of 202,224,323) the routine at `0x009d4` stores `0xa87ffff0` at `0x08740e40`: the first RAM store after the first cache operation that the PROM reads back (the read is at record 62,048; the two stores before it, at records 34,076 and 34,077, are never read). Nothing before it keeps a value in RAM, and the PROM runs registers only. The stock PROM executes one routine from RAM in all of slice 1, the exception handler it copies to physical `0x180` (first block at record 61,996).

**Before that point (executed, 21 functions, 7,292 bytes; offsets and sizes in the [analysis output](../notebooks/windy/indy-preram/report.txt)).** These are the vector table, the reset routine, the memory set-up and its helpers, the cache set-up, the memory test and the probe. The PROM also reads one flash word of data past `0x4a8a0` there, at `0x6dd18` (a value the reset routine writes to the memory controller), 4 bytes. The raw part so far is 7,296 bytes.

**After it (executed in slice 1, 114 functions, 26,612 bytes)**: offsets and sizes are in the [analysis output](../notebooks/windy/indy-preram/report.txt).

**Calls the capture did not take.** The executed set misses the error paths of the memory set-up and test, which print through helpers that run before any stack exists (inferred: the capture never calls them). Their static callees that the capture never ran (the closure over `jal` and `j`, leaving out the entries that start the monitor proper: `0x00624`, `0x007c4`, `0x00828`, `0x032a4`, `0x01ff4`, `0x030b4`) are 14 functions, 1,440 bytes: `0x14f0`, `0x1590`, `0x15e8`, `0x3bd0`, `0x3c10`, `0x3c34`, `0x3cd4`, and the routine behind the Config test at `0x0a810` with its six callees. Four vector-table targets the capture never ran (`0x0e40`, `0x0f18`, `0x0f20`, `0x0f28`, 560 bytes) are a third set. The Indy row keeps the first two sets raw: 35 functions and the one data word, **8,736 bytes**. Whether `0x0a810` (taken when Config bit 15 is clear, which the R4400's capture does not exercise) belongs is unknown until a capture with another CPU part.

**Compressed.** Whole image 237,814 (reproduces section 2.1); code `0`-`0x4a8a0` 116,512 and data 121,405 alone. With a set cut out of the image:

| Raw set | Raw bytes | Stream without it | Share it took | Free, *r* = 1.00 | 0.79 | 0.59 |
|---|---|---|---|---|---|---|
| executed before RAM (21 functions, 1 word) | 7,296 | 235,805 | 2,009 | -9,808 | 42,929 | 93,156 |
| and the error-path callees (35 functions, 1 word) | **8,736** | **235,292** | **2,522** | **-11,825** | **40,798** | **90,915** |
| and the four vector targets (39 functions, 1 word) | 9,296 | 235,100 | 2,714 | -12,625 | 39,956 | 90,032 |
| slice 1's executed functions (the old figure) | 33,904 | 222,435 (estimate) | 15,379 (estimate) | -38,966 | 11,012 | 57,459 |

The formula is the sums of [section 1.1](#11-the-sums): free = 524,288 - (raw + 5,208 + *C*) - (1.136 x raw + 5,916 + 1.065 x *r* x *C*) - 20,451, with *C* the stream without the raw set. The unpackers (5,208 and 5,916) and the ARC layer (20,451, the O2's) are the table's estimates, and the 1.136 and 1.065 growths are the O2's; only raw and *C* are measured here. With the old inputs the formula gives -39,035, 10,713 and 58,092, within 70 to 630 bytes of the old row (its ratios were rounded). The raw set's share of the stream is 0.29 of its size, against the 0.45 whole-image ratio the old row assumed: the vector table and the memory routines are repetitive, so cutting them out saves less than average.

**The Indy fits at *r* up to 0.95, not at 1.00.** The break-even ratio moves from about 0.84 to 0.95, and the margin at 0.79 is 40,798 bytes. At 1.00, with SGI's compiled big-endian bytes beside a little-endian rebuild, it is still 11,825 over. The Indigo2 row uses this figure for its own early code (8,736 bytes raw, 2,522 of stream, scaled onto its 198,139-byte image): its trace is not captured, so that is an estimate.

**What breaks when a function runs from RAM.** The PROM runs at `0x9fc...` and `0xbfc...`; moved code would run at `0x88...` or `0xa8...`.

- *Calls.* `jal` and `j` hold the low 28 bits of the target within the caller's 256 MiB region, so a call from flash cannot reach RAM and a call from RAM cannot reach flash, and a call between two moved functions keeps flash's low bits (`0xfc...`), which now point 252 MiB into RAM. Every one is rewritten, by the linker for our Rust and by a patcher for SGI's instructions moved as they are. For the 35-function raw set the sites are: 4,413 `jal` and 17 `j` between moved functions; 127 from raw to moved code (119 are the vector table's `j` slots, 8 bytes each, which would need a raw stub to jump through a register; 5 `j` and 3 `jal` are in the reset routine); 39 `jal` from moved code into raw routines (the print helpers `0x3bd0` and `0x3c10` take 37). A raw-to-RAM or RAM-to-raw call becomes `lui`, `ori`, `jalr`: three words for one.
- *Branches.* Whole functions keep their relative branches. Five branches in the image leave their function; each breaks if only one side moves.
- *Jump tables and function pointers.* 1,046 words past `0x4a8a0` hold a flash code address: 97 at a function start and 949 inside a function; 36 runs of three or more words (997 words) are switch tables. They are absolute, so each one pointing at a moved function is rewritten when the data is packed. Slice 1 reads 13 such words: 6 into code (three inside the formatted-print engine at `0x3d044`, three at `0x0b0f0`, `0x171c4` and `0x1713c`, which are function starts), 7 into data.
- *Data past `0x4a8a0`.* Slice 1 reads 231 flash words there after the boundary, in 82 runs between `0x4b120` and `0x7f048`, plus 43 words of the exception handler at `0x30e38`. The PROM reaches data through a built address (`lui` and `addiu`, or a load with an offset): about 1,560 such sites (5 raw, 105 in functions slice 1 runs after the boundary, 1,452 never run; a heuristic count, not tracing a register through branches), and 194 build a code address. Data in flash keeps working when code moves, since the absolute addresses are unchanged. But data is 121,405 of the 237,814 compressed bytes, so it must be unpacked too, and then every one of those sites and the 1,046 table words move to RAM addresses. A missed site would read erased flash (`0xff`) and the stored-request comparison would show it at the first read.
- *Return addresses as constants.* The reset routine sets `fp` to a flash code address and returns through `k0` and `k1` in the memory set-up and test (the package h notes in [the spec](../research/specs/spec-ip24prom-h.md)). Those functions stay raw, and any computed target must be raw or rewritten.

### 2.8 The Indy's one image, as built

`tools/pack/ip22dual.py` builds it from SGI's image, the little-endian PROM and the layer. It differs from the plan of section 2.7 in one choice: **only the code moves to RAM and is compressed; the data past `0x4a8a0` stays raw in flash.** Rewriting the 1,560 or so data-address sites section 2.7 counts would need a register traced through every branch, and a miss reads erased flash. Code addresses alone are far fewer, and they move by one constant: flash offset `o` runs at physical `0x086a0000 + o`, so `0x9fc0xxxx` becomes `0x886axxxx` and `0xbfc0xxxx` becomes `0xa86axxxx`, and a constant's low 16 bits never change. The RAM there is below the 768 KiB the PROM already marks as its own (memory descriptor type 6, `fn_02808`), so that call's start and length are patched to cover it (`ip22reloc.py`'s `RETYPE`: the OS must not take the code's RAM).

**What the move edits** (`ip22reloc.py`; its census on the real image, which a test pins). The raw set is section 2.7's 21 pre-RAM functions, 14 error-path callees and 4 vector targets (`ip22/prom/early.txt`, 39 functions, 9,292 bytes) plus the 6 inline text blocks; 294,836 bytes of code move.
- `jal` and `j` in moved code: 4,429 to moved code, rewritten to the RAM address; 39 to raw code (`0x3c10` 22, `0x3bd0` 15, `0xbd0`, `0xa904`), which land on a four-word trampoline the RAM image holds at the raw function's offset and that jumps to the flash original.
- Raw code that calls moved code (122 sites, six entries) keeps its target: the flash at each entry holds a four-word veneer to the RAM copy.
- `lui` constants naming moved code (150 in moved code, 2 in raw code: the `s8` function pointers at `0x544` and `0x3ebc`): the high half moves by one constant, found by following the constant forward through `addiu`, `ori`, `or`, `addu`, loads and stores, a branch's delay slot and its target, and a call's clobbered registers. None disagreed. Two of them are the bounds of the monitor entry's "called from inside the PROM" test (`0x62c`, `0x630`), which now bound the RAM image.
- 1,046 data words that are flash aliases of moved code (function tables, jump tables).
- One branch crosses the raw and moved line (`0x994` to `0x9d4`); the RAM image's trampoline at `0x9d4` serves it.
`undo` rebuilds SGI's image from the result, and `dangling` finds any jump, data word or constant that still names cleared flash; both run on every build.

**Flash map** (offsets): the vector table and SGI's raw code and data where they were; `0x10000` the layer's slot table, and the record page and layer in the free runs after it (three pieces, 76,484 bytes); `0x20000` the little-endian PROM (34 KiB of room; 33,385 bytes of code and data on 2026-12-27, linked there with `LE_AT`), its vectors at `+0x200`, `+0x280`, `+0x300` and `+0x380`; the compressed code (113,462 bytes, LZMA lc 1, lp 2, pb 2, against 116,512 for the whole code area before the patch) top-down to `0x2d4c0`; the unpacker's descriptor at `0x49000` and its code (3,844 bytes) at `0x49040`. 67,920 bytes of the code area and the old 1,536-byte tail stay erased. Everything of the little-endian half is stored word-reversed (`flash_order`); SGI's bytes are as SGI stored them, so the little-endian PROM reads its Newport tables with the byte lanes swapped (`dual-image`).

**Control flow.** Both CPUs fetch the same bits, so the five vectors (`0x0`, `0x200`, `0x280`, `0x300`, `0x380`) start with `mfc0 k0, Config; andi k0, k0, 0x8000`: Config.BE set takes SGI's original jump, clear takes the vector of the little-endian PROM. SGI's reset routine runs raw to `j 0xbfc02000`, whose flash word is now a veneer into the unpacker; the unpacker saves every register but `sp` and `at`, decodes to RAM through the uncached alias, restores them and enters `0xa86a2000`. The big-endian path clobbers `k0` before SGI's code runs (a divergence from stock). The exception targets at `0xe40` and `0xf30` (the three `0xf18`-`0xf28` stubs branch there) write `k0` before they read it, as read in the disassembly; no capture runs them.

**Checked.** Host tests: every census number, `undo` (SGI's image back byte for byte), `dangling` (none), the dispatchers on a small interpreter for either Config.BE, the packer's refusals and the image's bytes, and the unpacker's own code decoding the real relocated code under Unicorn (big-endian MIPS32): the output equals the RAM image, every register but `at` is as before, and it takes 31.7 million instructions (about 104 per output byte). `indy-le-prom-desktop` boots the little-endian half from this image (passed 2026-12-18 on iris 2311cb13d: the dispatcher sent the CPU to the little-endian half, which booted NT to the desktop; the flash is the packer's output, sha256 `03cdd28e...`). **Not checked, and unknown:** that the big-endian half boots, because no check boots it and the switch back is FW-IND-06; how long the unpacker takes on real hardware, which runs it uncached from flash like the reset path before it, and whether the code's RAM is clear of everything the PROM and the monitor do with memory below `0x08740000`; that the `k0` clobber is harmless on the reset vector's path (the reset routine at `0x3c0` is raw and was not read for it). The data (121,405 compressed bytes, about 219 KB raw) and the little-endian half are not compressed: the image has 69,456 bytes free without it.

**The auto-boot.** SGI's half is not patched at the automatic boot. It boots the program SystemPartition and OSLoader name, as it boots sash, and with OSLoader `nt` that is `nt` in the volume header (`chainload/ip22/src/nt.rs`, 796 bytes), which flips the CPU through SGI's own flip routine (Indy `0xbfc0a810`, in raw flash code) and restarts little-endian. The packer earlier redirected the one `jal` to the automatic boot (flash offset `0x2210`) into a veneer that called a big-endian build of `ip22/prom/src/ostype.rs` at `0x28000`; that hook and its flash room are gone, and the room is free. The `indy-os-type` and `indy-return` boot checks run both directions on iris.

### 2.9 The Indigo2's one image, as built

`ip22dual.py --board indigo2` builds the Indigo2's from the IP22 5.3 Rev E image by the same method as section 2.8, with the Rev E image's own numbers (`ip22reloc.py`'s `CODE_END_REVE`, `RANGE_BOUND_LUIS_REVE`, `RETYPE_REVE`). Its Rev E build needs the Rev E function list to be right where the move cares: the main routine at `0x21a0` is reached only by the reset routine's `j`, so the call scan had folded it into the error-path function at `0x212c` before it (`ip22/prom/hand-reve.txt` now starts it). Without that, the move would have kept the error path raw and taken the main routine with it, or moved the error path out from under a function that runs before RAM is usable.

**The raw set** (`ip22/prom/early-reve.txt`, 39 functions, 9,192 bytes) is inferred, not measured: no capture of the Rev E reset path was taken. `tools/pack/ip22early.py` derives it as the functions the vector table and the reset routine reach by `j` and `jal`, less the entries that start the monitor proper (the main routine, the monitor-entry function the reset routine jumps to, and the default vector handler). On the IP24 image that rule gives exactly the 39 functions the slice 1 capture measured, so it is the same rule applied to Rev E's code; no function in either set calls through `jalr`. A pre-RAM function the rule misses would run from erased flash on a big-endian start, so the claim to check is a big-endian boot of this image, which nothing runs yet.

**What the move edits** (the census, pinned by a test). 328,412 bytes of code move; 4,791 `jal` and `j` in moved code go to moved code and 39 to raw code (trampolines); raw code calls moved code at 119 sites through three veneers (`0x6cc`, `0x7d8`, `0x21a0`); 151 `lui` constants in moved code and 2 in raw code name moved code (none disagree); two are the bounds of the monitor entry's "called from inside the PROM" test (`0x640`, `0x644`); 1,129 data words are flash aliases of moved code; no branch crosses the line. The memory descriptor call (`0x2ab4`) covers the code like the Indy's: the code ends at `0x086f2b70`, below the 768 KiB the PROM already owns. `undo` gives the image back and `dangling` finds nothing.

**Flash map.** The code compresses to 125,767 bytes (LZMA lc 1, lp 2, pb 2), which only one free run holds (`0x1a650`-`0x40470`; an inline text block follows at `0x4047c`), so the stream ends at `0x40470` and the little-endian PROM sits above it at `0x40800` in a 34 KiB room (the Indy's `0x20000` would cut the run). The linker puts the ELF's headers in a page of their own when the code is not 64 KiB aligned, so `mkflash.segments` leaves out the segment at file offset 0. The unpacker's descriptor is at `0x49000`, as the Indy's, and the decoder's model sits at RAM offset `0x54000`, past the longer code. The layer's table is at `0x10000` and the layer (77,020 bytes and the record page) fills the free runs after it in six pieces; 88,208 bytes of the code area stay erased. The Indigo2's Newport tables (`0x71370`-`0x72fc8`) stay as SGI stored them, and the little-endian PROM reads them lane-swapped (`newport::in_stock_tables`, which also covers the Indy's).

**The auto-boot.** The Rev E main routine (`0x21a0`) calls the automatic boot (flash `0x10240`) at `0x2424` and `0x2490`; the packer leaves both as SGI wrote them (the earlier hook, built for flash `0x5000`, is gone). `nt` for the Indigo2 is linked for Rev E's flip routine (`0xbfc01f00`, raw flash code) and reads nothing itself: SGI's PROM reads the table from the HPC3's 93CS56 and picks the program.

**Checked.** Host tests: the census, `undo`, `dangling`, the packer's checks and refusals on the real image (the auto-boot calls left as SGI wrote them), the raw set against the code, the unpacker's code decoding the real relocated Rev E code under Unicorn, and the whole flash on an Indigo2 stand-in (the vectors, the half at `0x41000`, the layer through the slot table, Newport from the lane-swapped tables). `indigo2-le-prom-desktop` boots the little-endian half from this image. **Not checked:** that the big-endian half boots; how long the unpacker takes on hardware; whether the code's RAM is clear of what the PROM does with memory below `0x08740000`; that the `k0` clobber is harmless on the Rev E reset path.

## 3. Where the bytes live

### 3.1 Node flash

All of both halves go in the node's flash. The other flash on the machine is not used for storage.

| Place | Facts |
|---|---|
| IP27 node flash sectors 14 and 15 | The PROM log: variables, lists and error log, alternating between the two sectors as each fills (108-0170-001 p. 5-1, established). IRIX copies the log to `SYSLOG` and the PROM owns both sectors. Nothing of ours goes there |
| IP27 node flash, the part | "an AMD29F080 containing 1 MB ... 16 pages of 64 KB ... Sectors can be flashed (erased) independently" (108-0170-001 p. 5-1, established). The first identifier the stock PROM accepts, `(0x01,0xd5)`, is AMD's manufacturer code with what is recalled as that part's device code (inferred, no AMD data sheet is held). This answers [D-0032](../decisions/D-0032-flash-erase-safety.md)'s open erase unit for the IP27: 64 KiB |
| IP35 boot flash beyond 2 MiB | The Bedrock supports 16 MB of boot flash as two 8 MB parts (US 6,751,698, established), and the PROM's environment store is at 8 MiB + `0x1e0100`, in the second part (chips `platforms/ip35/boot-flash.md`). The 2 MiB is IRIX's flasher's limit, not the part's. Not used: the IP35 fits in 2 MiB at every *r* |

What IRIX's tools leave: on the IP27 `flash` rewrites sectors 0 to 13 and leaves the log. A stock image flashed from IRIX replaces the whole dual image, which is the documented way back to SGI's PROM and also how a user loses the little-endian side by accident.

### 3.2 The base I/O card

The Origin 2000 and Onyx2 have a base I/O card with its own flash, an AMD AM29LV800B of 1 MiB (chips `devices/baseio`, inferred from photographs) holding SGI's `io6prom.img`, 365,328 bytes. The CPU PROM decompresses the base I/O PROM "from master BaseIO card" and uses its internal copy only if there is no master base I/O. POD's `segs` and `exec` take a flag to pick the card's copy or the internal one (108-0170-001 pp. 2-7 and 4-18, established). The Origin 200 has no card and always runs the internal copy.

The card is SGI's and other users flash it, so swapping or reflashing it must not cost the little-endian side its menus. The rules:

- **Nothing of ours is on the card.** Everything fits in node flash ([section 1](#1-the-answer-per-machine)).
- **Flash operations on the card work from both modes.** Big-endian: IRIX's flash tools and the PROM's own flash commands behave as SGI's, and nothing in our image changes the card's layout or what those commands read. Little-endian: the same PROM commands, so the little-endian monitor carries them, compiled with the rest of the rebuild and tested against the card's flash model. Where those commands live is now read from the monitor's command table ([ip27/baseio](../../ip27/baseio/README.md), `commands.txt`): `flash`, `flashio` (the base I/O card's flash) and `flashcpu` (the node's) are monitor commands, handlers at `0x631f0`, `0x60fcc` and `0x61014` of the nested copy. The CPU PROM's POD mode may carry flash commands of its own, which is not read. A stock capture reaches only the commands' open of a file that does not exist; the erase and program paths are not run by any capture yet, so they are still SGI's bytes. They need a capture that gives the monitor a real file (the run tool's TFTP service is the candidate), and the little-endian monitor cannot claim the card's flash until they are source.
- **NT's updater.** The little-endian PROM's command covers a card update from its menu. Updating from running NT needs a program that erases and programs the card's flash, with the erase-safety rules of D-0032. It needs the access path to the card's flash from the Hub, which is not read yet. Whether to build it is a call for the owner ([section 9](#9-judgement-calls-for-the-owner)).
- **Which monitor runs.** On an Origin 2000 with a master base I/O card the big-endian half runs the card's monitor, as SGI's PROM does, and keeps its own copy as the fallback for no card. The little-endian half always runs its own monitor from node flash, since the card's is big-endian. After a card flash from IRIX the two halves can run different monitor versions. Each shows its own banner.

## 4. Whose bytes they are

- **The IP27 CPU PROM, slices 1 to 6, is our rebuild.** The big-endian half is its big-endian build. The little-endian half is the same source built little-endian.
- **The base I/O monitor is mostly SGI's bytes still.** Of its 1,806 functions, 719 (267,104 of 521,184 bytes of code) are in our source after the menu and 47 command-monitor commands: 41 in Rust and 678 as SGI's own instruction sequences written back as assembly, so the image equals SGI's byte for byte there. The other 1,087 (254,080 bytes) no capture runs yet and are SGI's bytes in the image. So "our bytes" is true of the rebuild's end state and of 51 percent of the monitor's code now, not of the monitor. It is still SGI's gzip stream until its rebuild lands. The PROM inflates that stream from its RAM copy and the copy must equal the image, so the unpacker rebuilds SGI's gzip stream from the LZMA of the monitor's ELF ([section 2.2](#22-sgis-gzip-streams-can-be-regenerated-exactly)). That is the interim trick and nothing more. It costs about 6,000 bytes of regenerator and its run time.
- **Once the monitor is rebuilt it is ours.** There is no gzip stream to match, so the regenerator and the inflate go. The monitor is stored and compressed however we like, in the one LZMA stream or in overlays, with whatever codec section 7 settles on. The CPU PROM's load step for it becomes a plain unpack. That step is one more declared divergence of the same kind as the unpack of the first proof: its flash reads and RAM stores leave the comparison, and everything after it is compared as before.
- **The same holds on the IP35** when its monitor is rebuilt, and on every machine whose firmware is rebuilt, for whatever SGI stored in a format we had to match.

## 5. Space techniques, ranked

Ranked by estimated bytes saved on the Origin 200 and 2000, the tightest machine. Each is marked measured or estimate. They do not all add. Rows 1 and 2 carry the fit, and the rest are margin and fallbacks.

| # | Technique | Saves on the IP27 | Basis | Cost and risk |
|---|---|---|---|---|
| 1 | One LZMA stream, the little-endian half delta-compressed against the big-endian half (code words swapped, data shared as is) | 97,000 at *r* = 0.79, 190,000 at 0.59, against storing the little-endian half alone | Measured on the O2: code 101,007 alone, 79,699 after the big-endian code (as built) and 59,865 (same level), data 29,487 alone and 5,028 after. Built and measured whole in [section 12](#12-the-o2-prototype-measured): 251,640 bytes as two streams, 187,106 as one. Scaled to the IP27's 464,251 bytes: estimate | The little-endian unpacker must decode the big-endian prefix first (section 7) |
| 2 | Both halves built with the same compiler settings | 91,000 (*r* from 0.79 to 0.59) | O2 measured: 19,834 bytes, a fifth of the little-endian code's cost. IP27: estimate by scale | Only for code both halves compile from one source. Frame-pinned assembly in the big-endian half shares nothing |
| 3 | A bytecode for the monitor's logic, run by a small VM in both halves | about 49,000 at 0.59 (range 7,000 to 117,000) | Estimate, [section 6](#6-a-bytecode-monitor-the-elite-option); measured 15,814 at 0.59 on the IP27 ([section 6.5](#65-measured-on-the-monitors)) | The logic must be rewritten in a new language. The big-endian half's proof weakens |
| 4 | Compress the early code that runs once RAM is usable | up to 41,000 | Estimate: both halves' 69,966 bytes of pre-memory code at the 0.413 the CPU PROM's low region measures. Only the code before RAM works must stay raw, and that part is unmeasured | The first stage of the big-endian half no longer runs in place from flash, a declared divergence. The cache-as-RAM region that would hold it is 32 KiB and also holds the stack (observed once), the early code is 32,756 bytes |
| 5 | Code-size builds of cold paths: `opt-level = "z"`, lower inline limits | 7,000 to 20,000 | Estimate. One measurement anchors the low end: `z` saved 1.1 percent of the big-endian rebuild's overflow code ([ip27/prom](../../ip27/prom/README.md)). 1 to 3 percent of the compressed pair is the range | Level `z` is already assumed in *r* = 0.59. Frame-pinned functions cannot change |
| 6 | Merge identical functions (linker folding or LLVM's function merging) | up to about 20,000 | Unmeasured, a few percent of code is typical | Folded functions share an address, which the big-endian comparison's per-function ranges must allow |
| 7 | Tuned LZMA settings: lc 1, lp 2, pb 2 | 7,250 on the big-endian half | Measured: 4,502 on the monitor, 2,748 on the body. The little-endian suffix gains less (not measured) | A small change to the decoder. Already in the sums |
| 8 | Drop the gzip regenerator once the monitor is rebuilt | 6,000 and the regeneration's run time | Estimate | None |
| 9 | Tables generated at start-up | a few thousand | Estimate: LZMA already shrinks regular tables, and a table that looks random (a CRC table) saves its size less the generator. No list of the tables yet | Start-up work the stock PROM does not do. Not for any table the comparison reads before it is built |
| 10 | One shared compressed string dictionary | small | Estimate. The strings are 56,724 bytes at 28,308 and 28,416 compressed, and the single stream already shares them across both halves and across CPU PROM and monitor (24,922 saved, measured). A separate dictionary matters under overlays (below) | A second decoder path |
| 11 | Procedural boot art, drawn by code instead of stored pixels | under 1,000 | Measured bound: the O2's logo is 1,084 bytes. The O2 badge is already stored as 978 bytes of row runs that code draws, not pixels: it costs 991 bytes in the little-endian image alone and 3,389 in the dual stream ([section 12](#12-the-o2-prototype-measured)), so nothing is left to move into code ([prom-boot-art](prom-boot-art.md)). The four fonts are neutral and cost the little-endian half nothing. The Indy's badge (about 2.2 KB) is the case where it decides a fit | Drawing code costs bytes too. Needs the Indy's drawing primitives |
| | Byte-order-neutral data stored once | counted in row 1 | O2 measured: data 29,487 to 5,028 | A separate shared-data table would do worse than the single stream |

Set aside by measurement or by time:

- **A MIPS branch filter** makes code 3 to 7 percent larger (section 2.1, measured).
- **zstd with a dictionary or `--patch-from`** is 18 to 21 percent larger than the single stream (section 2.4, measured).
- **A context-mixing codec** of the paq and Crinkler family. Published figures put it well under LZMA on x86 code. It decodes tens of times slower, and the budget of section 7 does not allow that for the bulk. Estimate, not measured here. It could serve cold overlays only.

Worth measuring on the O2 builds before any is counted: a field-split transform (opcode, register and immediate bits into separate streams) and ordering functions so similar ones sit together. Both are known for fixed-width RISC code. Neither is measured here, and the branch filter shows that a transform can lose.

Techniques that buy time or RAM, not flash bytes:

- **Overlays for rarely used parts** (full diagnostics, help, large menu assets), unpacked on entry. They save no flash. The compressed bytes stay in flash, and a separately compressed overlay loses the matches it would have had in the one stream. The gain is decode time at start-up and RAM. The string dictionary (row 10) and a shared base for each overlay recover some of the loss. The size of the loss is what the O2 prototype measures ([section 10](#10-next-steps)).
- **LZ4 for the start-up-critical parts**, LZMA for the bulk. LZ4 costs flash: 1.47 times LZMA on the CPU PROM's low region (226,165 against 154,068, measured), so the 152,748 bytes the stock run executes cost about 29,500 bytes more per half (estimate). It saves about 13 million instructions per half. Section 7 says when to pay that.

No code is dropped for being unused (decision 7). The 336,356 bytes of CPU PROM code the stock run to `Loading BASEIO prom ..... DONE` never executes (833 of 1,266 functions, measured) stay in the image, and are the first candidates for overlays, not for deletion.

## 6. A bytecode monitor, the elite option

### 6.1 What it is

A compact bytecode for the monitor's logic (menus, command parser, help, `hinv` formatting), run by a threaded-code VM in the Open Firmware FCode and Forth tradition. Open Firmware (IEEE 1275-1994) ships drivers as FCode: byte-coded tokens, one byte for the common words and two for the rest, with multi-byte values fixed big-endian in the stream, run by a small interpreter native to each machine. That is era-correct and byte-order-neutral by construction. Here the bytecode is stored once and run by a tiny native VM in each half. Hot paths stay native: device access, the console, string output, copying and the diagnostics' bus patterns. The VM's load and store primitives are the only place the byte-order reversals live, so the logic does not carry them. That removes part of the 13.6 percent the little-endian build grows by (section 2.4), a gain not counted below.

MIPS16 and microMIPS are not an alternative, since the R10000 and R5000 implement MIPS IV and neither (software expectation, not checked in the manuals).

### 6.2 Density

Published figures for bytecode against native code are wide. Interpreted bytecode is about half the size of hand-written native C ([Luckow et al., 2016](https://kasperluckow.com/papers/ccpe2016.pdf)). Java bytecode expands 2 to 3 times when translated to x86 and more on RISC targets ([Microprocessor Report on picoJava, 1996](https://www.ardent-tool.com/CPU/docs/MPR/19961028/101407.pdf)). One embedded study (a bytecode translation unit, ARM and MIPS) found 16 to 38 percent smaller. The 16-bit encoding MIPS16 reaches about 60 percent of MIPS-III ([Lefurgy et al., CSE-TR-342-97](https://www.eecs.umich.edu/techreports/cse/97/CSE-TR-342-97.pdf)). The estimate used here is a raw size of **0.5 of native MIPS** (range 0.35 to 0.65). These are estimates from outside, not measured on SGI's monitor. Nothing was built.

The flash holds the compressed size, which is a different number. Native MIPS code compresses to 0.362 under LZMA (the IP27 monitor, 268,418 of 741,486, measured) and 0.340 (the O2's code). A bytecode has less redundancy left, so it compresses less, taken here as **0.7 of its raw size** (estimate, to be measured on a sample). Compressed bytecode is then 0.35 of native raw size, which is no better than native code compressed alone. The bytecode saves nothing by being dense. It saves by being stored once.

### 6.3 What it saves

The monitor's code is about 85 percent of its 741,486 bytes (estimate from the CPU PROM's measured ratio, 489,104 of 564,153). The logic that could be bytecode is a share *f* of that code, **0.4** here (range 0.2 to 0.6, not measured: it needs the monitor's functions classified, [section 10](#10-next-steps)). A VM costs about 4,000 bytes a half (estimate). Savings are against the native pair at *r* = 0.59:

| Scenario | Bytecode in both halves | Bytecode in the little-endian half only |
|---|---|---|
| Central: *f* 0.4, density 0.5 | saves 48,869 | **costs 38,392 more** |
| Dense: *f* 0.6, density 0.35 | saves 117,011 | costs 15,881 more |
| Sparse: *f* 0.2, density 0.65 | saves 7,199 | costs 34,431 more |

At *r* = 0.79 the central case saves 67,122 in both halves and costs 20,139 more in one. A little-endian-only VM breaks even only when the compressed bytecode is below 0.21 of native raw size (0.29 at *r* = 0.79), against 0.35 central. It does not pay. The measurement in [section 6.5](#65-measured-on-the-monitors) replaces the central figure: 15,814 saved at *r* = 0.59 on the IP27.

### 6.4 The tradeoff, plainly

The comparer proves the big-endian half identical to stock in device requests, RAM stores and console. A VM-run monitor keeps requests and console, since the VM calls the same native routines for every device access and print. Its RAM stores change: a function's own frame is already excluded from the comparison (stores through `sp`, [ip27/prom](../../ip27/prom/README.md)), but the VM's data and return stacks are stores through other registers and need one more declared region. Stores to the monitor's globals and buffers still compare, but only if the rewrite performs them in the same order and values. A rewrite rather than a function-by-function rebuild will not always. So:

| Option | Flash saved | The big-endian half's proof | Other cost |
|---|---|---|---|
| **1. Both halves run the bytecode, stored once** | about 49,000 at *r* = 0.59 (range 7,000 to 117,000) | Requests and console identical. RAM stores identical outside the VM's own region, and per-function declarations where the rewrite orders global stores differently. Weaker than today's | The logic is rewritten in a new language: a Forth source, or a Rust-to-bytecode compiler that does not exist. Neither is the spec-then-Rust route of [prom-rust-pipeline](prom-rust-pipeline.md). Threaded code runs about 10 to 30 times slower than native (estimate), fine for menus, to be checked for the `hinv` probes |
| **2. The big-endian half stays native and stock-identical, only the little-endian half runs the VM** | none, a loss of 38,000 (central) | As today: requests, RAM stores and console | The same rewrite, for the little-endian half alone |
| **3. Neither (recommended)** | 0 | As today | None |

Option 2 keeps the proof and loses the flash, so the choice is between 1 and 3. The IP27 fits without a VM when both halves are built alike (87,000 to 93,000 free at *r* = 0.59). Option 1 is worth having if the finished *r* comes in near 0.79, where the node has no margin. That is a measurement the rebuild gives later, so the VM is a reserve. [Section 9](#9-judgement-calls-for-the-owner) asks for the call.

### 6.5 Measured on the monitors

Built 2026-11-28 as a prototype ([tools/pack/elite](../../tools/pack/elite/README.md)); nothing here ships. It re-encodes SGI's compiled MIPS mechanically (the integer subset, delay slots folded, shapes chosen from the corpus) and checks the interpreter against Unicorn on 210 random programs that use every mnemonic. A rewrite in a bytecode language would not carry compiled register traffic, so these densities are a ceiling on size, not a floor. Not independently reviewed.

Cold means no block of the stock runs (`ip27/baseio/executed.d`, runs b5 and b6) fell in the function. The IP27 monitor has 1,087 cold functions of 1,806, 254,080 of 521,184 code bytes (48.8 percent, measured). The IP35 monitor has no capture: its 2,728 functions hold 943,672 code bytes, and 98,296 of them match a cold IP27 function (shared four-grams of mnemonics, similarity 0.6 or more), 55,912 a hot one. The IP35 figures use three assumed cold sets: that matched set, a random 48.8 percent of its code, and a random 63 percent (the IP27's hot code grown by a third). The CPU PROMs, for scale: 336,356 of 489,104 bytes cold on the IP27 (68.8 percent), 458,428 of 572,336 on the IP35 (80.1 percent), by the stock run to the last console line. Their code is hardware set-up, the part the interpreter cannot carry.

| | IP27 monitor (Origin 200, 2000) | IP35 monitor, matched set | IP35, 48.8 percent | IP35, 63 percent |
|---|---|---|---|---|
| Cold functions, bytes | 1,087, 254,080 | 526, 98,296 | 1,211, 460,516 | 1,634, 594,668 |
| Converted (bytes native raw) | 707, 192,768 | 222, 76,360 | 961, 345,324 | 1,291, 457,056 |
| Bytecode raw, ratio to native | 134,937, 0.700 | 53,282, 0.698 | 246,479, 0.714 | 325,784, 0.713 |
| Bytecode alone in LZMA, ratio to native alone | 86,665, 1.084 | 37,005, 1.054 | 148,810, 1.093 | 195,503, 1.096 |
| Native cold code in the image's LZMA stream (C) | 69,187 | 28,256 | 111,598 | 152,681 |
| Bytecode, stubs and tables in that stream (B) | 89,023 | 38,359 | 152,433 | 200,001 |
| Stubs (12 bytes each) | 396 | 154 | 773 | 926 |
| **Saved, one order** | **-22,359** | -12,626 | -43,358 | -49,843 |
| **Saved, both orders, *r* = 1.00** | **44,181** | 12,983 | 65,593 | 100,191 |
| **Saved, both orders, *r* = 0.79** | **29,651** | 7,049 | 42,157 | 68,127 |
| **Saved, both orders, *r* = 0.59** | **15,814** | 1,398 | 19,837 | 37,591 |

Saved is LZMA bytes of the whole monitor image (lc 1, lp 2, pb 2) as it is, against the image with each converted cold function replaced by a stub (only the ones native code, a data pointer or an address built by `lui` can reach; the rest are zeros) and the bytecode, shape table and call table appended. Both orders is `C x (1 + r) - B` less the interpreters, 2,523 bytes (big-endian) and 2,647 (little-endian after it) compressed. The cold functions that do not convert (SGI's coprocessor, cache and trap words, `jr` jump tables, branches out of the function) stay native: 124 of the IP27's 1,087, and 256 more are under 24 bytes, too short to be worth a stub.

What it says:

- **The bytecode is not smaller than native code once both are compressed**: 1.05 to 1.10 times, on SGI's code and on the O2's Rust (big-endian 1.098, little-endian 1.096). It is 0.65 to 0.71 of raw size. A single byte order loses 12,600 to 49,800 bytes. All of the saving is that the second order stores nothing.
- **The saving is below section 6.3's estimate of 48,869 at *r* = 0.59** for the IP27: 15,814 measured. It breaks even at *r* = 0.36. At *r* = 0.79 the IP27 had -3,939 bytes free (2,061 once the monitor is rebuilt, section 1); 29,651 more would leave 25,712 (31,712), if the little-endian half really costs 0.79 of the big-endian one.
- **Two compiled builds do not share their bytecode**: on the O2, the little-endian firmware's native code costs 0.57 of its own size after the big-endian code, its bytecode 0.84. Only a bytecode compiled once from source is stored once.
- **The interpreter is 7,193 bytes big-endian (6,196 code, 997 tables) and 7,785 little-endian**, not 4,000. It counts everything it reaches, the entry shim included.
- **Decode cost**: 172.7 interpreter instructions per bytecode op (168.7 to 175.9 over 40 random programs, big-endian, Unicorn), so cold code runs about 170 times slower than native. Optimised for size (`opt-level` z) it is 285 per op and not smaller. Start-up gets cheaper: at the 88.6 instructions per output byte of section 12.3 (a rate measured on the O2's stream, not this one), the IP27's 192,768 converted bytes become 134,937 of bytecode and 3,780 of tables, about 4.8 million fewer instructions.

Caveats:

- The big-endian half no longer runs SGI's bytes in the cold part, so the comparison against the stock image weakens for those functions ([section 6.4](#64-the-tradeoff-plainly) option 1). This is the interpreter the owner ruled out for SGI's bytes ([section 0](#0-what-the-owner-decided-on-2026-11-27)) in another encoding. The measurement says what it would cost to have one; it does not propose it.
- Cold code assumes big-endian data. The interpreter's loads and stores reverse bytes on the little-endian half, so every structure the cold code shares with the little-endian half's hot Rust must be read big-endian there too.
- The bytecode is SGI's compiled code in another encoding and the packer would run on the user's own image. It is not our rebuild. The saving against a rebuilt little-endian half assumes *r* applies to the rebuild of 1,087 cold functions, which is not written.
- The IP35 cold sets are assumptions (the random sets are not real cold functions); the matched set is a lower bound.
- A little-endian `lwr` that loads part of a word sign-extends in the interpreter, as QEMU's MIPS64 and Unicorn do. The R10000 manual was not checked for the upper bits. `add`, `sub`, `addi`, `dadd` and `dsub` do not trap on overflow in the interpreter.
- Cold code that takes a function's address needs that function's stub; the survey finds them by `jal`, data pointers and `lui` pairs and no more. RAM grows by the bytecode (134,937 bytes) because the native layout keeps its zeroed holes.

## 7. No visible decode delay

The budget is a proposal for the owner to set. Time on the model is a count of instructions, so each figure is converted at 195 MHz and one instruction per cycle (estimate, not a bound):

- **No silent gap over 100 ms**, about 19.5 million instructions. A decode step either stays under that or prints progress, as the stock PROM's dots do.
- **At most 5 percent added to the cold path** on the big-endian side, and 10 percent on the little-endian side, measured to the first prompt. The stock path is 1,071 million instructions to the CPU PROM's last line, then about 38 million more to `Option?` ([ip27-compressed-prom](ip27-compressed-prom.md)). 5 percent is about 55 million instructions.
- **A warm reset adds nothing.**

Where the estimates stand, at the LZMA decoder's measured upper bound of 96 instructions per output byte:

| Decode | Instructions | Against the budget |
|---|---|---|
| Big-endian, everything eager: CPU PROM body 54 million, monitor 71 million | 125 million | 11.3 percent, over. Plus the interim regeneration, unmeasured |
| Big-endian, CPU PROM body eager, monitor lazy | 54 million plus the part used before the prompt | 4.9 percent for the body alone. The monitor's lazy share is unmeasured |
| Little-endian, everything eager: the big-endian prefix as dictionary, then its own suffix | about 260 million | 23 percent, far over |
| One 100 KB overlay | 9.6 million | 50 ms, under the gap limit |

An eager decode fails the budget on both sides, and the little-endian side fails by the most. How the owner's rules meet it:

1. **Unpack only the half being booted.** The big-endian unpacker stops at the stop point and never touches the little-endian bytes. The little-endian half cannot skip the big-endian prefix, since it is the dictionary the swapped code is coded against. That is the cost of row 1 in section 5.
2. **Interleave by module, decode lazily.** Store the stream as pairs, big-endian module *k* then little-endian module *k*. The little-endian side decodes big-endian module *k* only when it needs little-endian module *k*, so only the modules it uses before the prompt are paid for.
3. **Overlays unpack on entry,** in units of at most about 200 KB raw (about 100 ms). The cold parts of section 5 are the candidates.
4. **LZ4 for what the first screen needs, LZMA for the rest.** Only if rules 1 to 3 leave a gap over 100 ms, since the whole executed set costs 29,500 bytes a half to save about 70 ms (estimate at 5 to 10 instructions a byte for LZ4).
5. **Keep the unpacked image in RAM across a warm reset,** checked by a checksum before reuse. Not built, and not correct as first written ([notebook](../notebooks/windo2.md#2026-11-29-whether-a-restart-keeps-the-unpacked-firmware-image)). The PROM's memory set-up leaves the image's range alone (established, our source). A checksum over it fails after any run, because the firmware writes its data chunk and `cache_init` drops dirty lines on every re-entry, so only the text and read-only data (344,320 bytes) can be checked, at about 0.2 to 0.46 million instructions (arithmetic). A skip needs the image split at the data chunk into two streams first, so a match decodes only the data (about 4.3 million instructions big-endian, estimate); the flash cost of the split is unmeasured. It helps only the PROM's own re-entry (`init`, the ARCS restart slots), not an NMI, which hands to the OS or cold-resets, nor a switch between the OSes, which is a cold reset.

How it gets measured. The comparer's captures carry an instruction count for every record, as the first proof's did (slice 2 ends at instruction 89,983,280 stock and 108,082,993 packed, 18.1 million added). For each build, take the instruction count at every console line, once from the stock image and once from the packed one under the same model. The difference per step is the added time and the largest difference between consecutive console bytes is the longest silent gap. Convert at 195 MHz. Real time needs a clock on hardware, which the project does not assume is online, so the model count is the gate and a hardware timing is a later check. The O2 prototype ([section 10](#10-next-steps)) gives the first real numbers.

## 8. Recommendation

Every machine gets the same shape: a start-up block, the big-endian PROM and the little-endian PROM in one LZMA stream with two stop points (lc 1, lp 2, pb 2, the little-endian code words swapped to match), only the minimal early code raw, both halves our rebuild built at the same level, unpacked by half and by module as section 7 sets out. Per machine:

| Machine | Recommended | Why |
|---|---|---|
| Origin 200, Origin 2000, Onyx2 | Everything in node flash, nothing on the base I/O card. Both halves our rebuild built alike, the little-endian half with its own monitor compiled from the IO6 rebuild. Until then SGI's monitor gzip stream, regenerated at unpack | Fits at *r* = 0.59 with 87,000 to 93,000 free and not at 0.79. The sections 5 and 9 ladder covers the gap |
| IP35 family | Both halves in one stream | Fits at every *r* with 466 KB or more free. The room covers the Rust rebuild's growth |
| O2 | Both firmware segments in one stream, the big-endian firmware at -Oz too | Fits with 222,596 free, measured with both halves at -Oz ([section 12.1](#121-flash-bytes-each-technique-on-and-off-measured-dualpackpy-measure)); -Oz on both sides adds 19,834 |
| Indy, Indigo2 | Both compressed, only the minimal early code raw, the rest unpacked to RAM and run there. Both halves our rebuild built alike. Procedural art for the badge | Fits at *r* of 0.95 or below, 40,798 free on the IP24 at 0.79 and 90,915 at 0.59 (estimates on a measured early-code figure). It does not fit with SGI's compiled big-endian bytes beside a little-endian rebuild (*r* = 1.00) |
| Octane | Both uncompressed if the fitted part is 2 MiB or more, otherwise both compressed (666 KB at *r* = 1) | The part is unknown |

What has to be built, in order of value: the stream with two stop points and the word swap in `tools/pack` (small), lc 1 lp 2 in the unpacker (a small change), the little-endian unpacker, the gzip-6 regenerator (the largest new piece, and interim), the IO6 monitor rebuild with its flash commands, and a reader of the base I/O card's flash in the little-endian PROM.

## 9. Judgement calls for the owner

1. **The bytecode monitor.** Option 3, build nothing and keep it as a reserve, is recommended. Option 1 saves about 49,000 bytes by estimate and 15,814 as measured ([section 6.5](#65-measured-on-the-monitors)), and weakens the big-endian proof. Option 2 saves nothing. Revisit when the finished *r* is known.
2. **The ladder if the IP27's *r* comes in above 0.79.** In order of cost: tuned LZMA (already counted), cold-path size builds and function merging (rows 5 and 6), generated tables and procedural art (rows 9 and 11), compressing the early code (row 4, a declared first-stage divergence), the bytecode (row 3, a rewrite). Approve the order.
3. **What "identical to stock" means for the big-endian half.** Identical in requests, RAM stores and console from the end of the unpack step on. The unpack step's flash reads and RAM stores, from the monitor rebuild the monitor's load step, and on the Indy instruction fetch from RAM instead of flash, are declared divergences, as the first proof's were.
4. **The decode budget** of section 7: 100 ms a silent gap, 5 percent added on the big-endian side, 10 percent on the little-endian side.
5. **An NT-side updater for the base I/O card's flash.** The little-endian PROM's command comes first. Say whether a program for running NT is wanted now.
6. **Which monitor runs on a card-equipped Origin 2000.** Recommended: the big-endian half the card's, as SGI's PROM does, and the little-endian half its own, so after an IRIX card flash the halves can differ.

## 10. Next steps

1. **The IO6 monitor rebuild**, the next IP27 PROM job, started: [ip27/baseio](../../ip27/baseio/README.md) holds the stock capture from the monitor's first instruction to `Option?` (5.18 million records; the 38 million are the CPU PROM's run before it) and slice 1, rebuilt. Its function counts per slice are there for the classification below. Check the budget first: with both halves built alike the node has 93,211 bytes free after the rebuild, so the rebuilt monitor's compressed pair (about 430,000 bytes) may grow 22 percent before the code area is full, and 0.4 percent at *r* = 0.79. Classify its functions into those that run before the prompt, overlay candidates and bytecode candidates, which settles *f*. The rebuild must include the flash commands the little-endian side needs for the base I/O card.
2. **Done on the O2 ([section 12](#12-the-o2-prototype-measured)): decode timing, the overlay penalty, the badge. Not done: overlays that run.** The O2 is the only complete little-endian build and has 222,596 bytes free, so it proves the mechanisms and the timing, not the fit.
3. **`tools/pack`:** the stream with two stop points, the word swap and the little-endian unpacker are done (`dualpack.py`, `ip32/prom/unpack`). Module interleaving and lazily decoded code overlays are not.
4. **The Indy:** measured in [section 2.7](#27-the-indys-early-code-measured-2026-11-29): 8,736 bytes raw. The relink is built for the code ([section 2.8](#28-the-indys-one-image-as-built)); not done: a boot of the big-endian half, the IP22's own capture, and a capture with another CPU part for the Config test's path.
5. **The base I/O card's flash:** read chips `devices/baseio` and the PROM's flash routines for the access path and the erase unit, and list the commands each half needs.
6. **Measure on the O2 builds** the field-split transform and function ordering, and a bytecode sample's compression ratio.

## 11. Unknowns and what settles them

| Unknown | What settles it |
|---|---|
| *r* for the IP27 and IP35, and the little-endian build's growth there. Both are O2 figures applied to other machines | A little-endian build of the IP27 CPU PROM rebuild, then `codecs.py pair` against the big-endian one |
| The share of the finished big-endian rebuild that is SGI-instruction assembly (frame-pinned functions), which shares nothing with the little-endian build | The standalone IP27 image's function list, by `modmap.py` |
| The pre-memory code each half keeps raw: 32,756 bytes on the IP27 big-endian side (measured). The little-endian side and the IP35 (the IP27 figure here) are estimates. The Indy's is measured, 8,736 bytes ([section 2.7](#27-the-indys-early-code-measured-2026-11-29)), on the R4400 path | The first packed little-endian image. The IP35 slice that reaches its copy step |
| The regenerator's size and run time, and the decode instruction counts of section 7 | Building it, then the capture comparison of section 7 |
| Whether a little-endian CPU reads Hub, Bridge and flash words as values or swapped (chain-load risk 2). It also decides how many reversals the little-endian build carries and so *r* | The QEMU lane change, then hardware |
| Where the base I/O flash commands live, the card's flash access path and erase unit | Reading chips `devices/baseio` and the PROM's flash routines in the rebuild |
| The logic share *f* of the monitor and the bytecode's real density and compression | The slice 7 classification, a bytecode sample, `codecs.py size` |
| The field-split and ordering gains. (The overlay penalty is measured on the O2, section 12.) | `codecs.py` on the O2 builds |
| Whether the data chunk can be restored after a restart, and what a real O2's RAM holds after an NMI or a cold reset. The PROM's own memory set-up is read and leaves the image alone (section 7 rule 5) | A RAM diff at stage two's entry after `init`; hardware for the NMI and cold reset |
| The IP35 and Octane fitted flash parts | A part number from a board photograph or the parts' identifiers |

## 12. The O2 prototype, measured

Built and booted 2026-11-27 from shoji `main` `05f9fa32`: `tools/pack/dualpack.py` packs, `ip32/prom/unpack` is stage two, [ip32/prom/README.md](../../ip32/prom/README.md#dual-order-image-prototype) says how it fits together. Everything marked measured is a number from the files named; QEMU is the O2 branches (`sgi-origami-o2-unified-20261122`, `build-fast`), SGI's PROM 4.18 (`11230c35...`). Not independently reviewed.

What the image is. The flash starts with words both byte orders run: word 0 is `b 0x44` in either order; at `0x44` a big-endian CPU takes `j` to the loader's reset code, and a little-endian CPU reads that word as `movn $30,$0,$1` and takes the byte-reversed `j` after it to its own loader, `0x6c000` up (the byte reading of a flash word, the model's, which [chain-load](chain-load.md#32-the-dual-order-boot-block) rates an approximation; the hardware reading is unknown). SGI's loader, `post1` and the `firmware` segment are the big-endian half in SGI's places; the little-endian loader and `post1` follow at SGI's offsets plus `0x6c000` (the loaders are linked for that shift, because SGI's layout fixes their addresses). The `firmware` segment is a load map of one chunk, stage two: post1 copies it and jumps to a thunk that branches by byte order to the unpacker built for it (3,620 bytes big-endian, 3,952 little-endian). One LZMA stream (lc 1, lp 2, pb 2) holds the big-endian RAM image, then the little-endian one with its code words swapped. The big-endian unpacker decodes the first image where the firmware runs; the little-endian one decodes both into scratch RAM, swaps its code back and moves it home. Both flush the caches over the image and enter the firmware with post1's registers. The NT ARC layer is stored packed and decoded when Start System offers the boot to it: the one overlay that runs.

The shipped image is the same pack with both firmware builds as ship variants (`ip32/prom/tools/run/ship-image.sh`). `dualpack.py check` runs on the host after every pack and compares the flash with the builds it was made from: size within 524,288 bytes, every segment's sums, the big-endian and little-endian halves decoded from the stream (code words swapped back) equal to their builds, the little-endian loaders and the ARC layer equal theirs. The numbers are in [the notebook](../notebooks/windo2.md#2026-11-29-the-shipped-o2-dual-image-is-packed-and-checked-on-the-host).

### 12.1 Flash bytes, each technique on and off (measured: `dualpack.py measure`)

Compressed bytes of the firmware's RAM image (393,184 bytes each side), both halves at -Oz, the little-endian one without `nt-arc` unless said. Every build has the stock firmware's assets (`SHOJI_PROM_FIRMWARE=UNPACK/segments/firmware.bin`; without them the bitmaps and fonts are zeros and the first row reads 175,661), on shoji `main` `8db02707`. [The notebook](../notebooks/windo2/o2-lzma-tuning-20261129.md#with-the-stock-firmwares-assets-the-sizes-the-flash-carries) has the one script that reproduces the table and the free-bytes line.

| Technique | Off | On | Saved |
|---|---|---|---|
| One stream, little-endian code words swapped | 251,640 (two streams) | 187,106 | 64,534 (25.6 percent) |
| The word swap itself | 226,066 (one stream, not swapped) | 187,106 | 38,960 |
| lc 1, lp 2, pb 2 | 189,450 (lc 3, lp 0, pb 2, what the IP27 decoder fixes) | 187,106 | 2,344 (1.2 percent) |
| Both halves at the same level | 212,213 (big-endian -Os, little-endian -Oz) | 187,106 | 25,107 |
| -Oz for the big-endian half alone | 128,061 (-Os) | 122,754 | 5,307 |
| The NT ARC layer packed, decoded on use | 46,800 raw | 20,569 (20,640 as a flash segment) | 26,231 |
| Overlays for 44 never-run modules (little-endian with `nt-arc`, the earlier build of section 12.4, not remeasured) | 192,228 | 221,103 to 237,808 | **cost** 28,875 (one overlay for both halves) to 45,580 (one per half), section 12.4 |
| Badge code and data (`boot-art`) in the little-endian half | 187,106 | 190,495 | **cost** 3,389 (991 in that image alone) |
| `nt-arc` hook and badge (little-endian ship build with `nt-arc`, not shifted) | 187,106 | 193,487 | **cost** 6,381 (3,389 alone) |

The boot badge is already stored as 978 bytes of row runs that 140 lines of code draw, not as pixels (183 by 79 would be 14,457), so a procedural version has nothing left to remove. It costs more in the stream than alone because code present in one half only moves what follows it away from its twin.

The whole image: segments of 301,692 bytes (the two orders' `sloader` and `post1`, 36,164 each, the dual `firmware` segment 206,812 of which the stream is 193,474, `env` 1,008, `version` 904 and the packed layer 20,640 with its segment header) in 524,288 (the stream is the little-endian build with `nt-arc` at the flash shift), **222,596 free** (the estimate for *r* = 0.59 was 232,638; the little-endian half's hook and badge, 6,368 bytes in the image, and the layer's 20,640 account for most of the difference).

### 12.2 *r* for the O2, built alike (measured)

*r* is what the little-endian part costs after the big-endian part in one stream, over its cost alone.

| | Big-endian -Oz, little-endian -Oz | Big-endian -Os, little-endian -Oz |
|---|---|---|
| Code (the text chunk) | **0.599** (59,235 of 98,885) | 0.795 (78,602 of 98,885) |
| Data (the other chunks) | 0.162 (4,850 of 29,891) | 0.170 |
| Whole image | 0.499 (64,352 of 128,886) | 0.653 |

The code figures match the earlier estimates, 0.59 and 0.79, taken on the function sections alone. With the `nt-arc` build as the little-endian half *r* is 0.634 for code (the hook and the badge have no big-endian twin).

### 12.3 Decode time (measured as instructions; wall time estimated)

Stage two's instructions from its thunk to the firmware's first block: big-endian **34,819,628**, read from the pc-trace capture of the dual image on QEMU's o2 (the firmware's first block at instruction 38,737,308, stage two's first at 3,917,680) and equal to the count Unicorn gives for the same chunk (`dualcount.py`). Little-endian **57,371,699** (Unicorn, not captured on QEMU: the plugin's little-endian mode is not landed). That is 88.6 instructions per output byte big-endian and 73 per byte little-endian (two images decoded). Built at -O2 the unpacker is 7.4 percent faster (32.25 and 53.15 million) and 1,544 and 1,592 bytes larger; not taken.

Wall time is the instruction count at one instruction per cycle (the design's rule, an estimate, not a bound: it ignores cache misses and the uncached flash and RAM accesses of real hardware):

| | Instructions | 180 MHz R5000 | 195 MHz R10000 |
|---|---|---|---|
| Big-endian | 34.8 million | 193 ms | 179 ms |
| Little-endian | 57.4 million | 319 ms | 294 ms |
| The ARC layer when Start System offers it (estimate: 88.6 per byte of its 46,796) | about 4.1 million | 23 ms | 21 ms |

Against the budget of [section 7](#7-no-visible-decode-delay):

- **Added time**: the big-endian firmware starts 34.6 million instructions later than SGI's copy does (instruction 38.74 million against 4.09 million; the packed segment reads less flash, which the model does not price), 3.3 percent of the stock run's 1,057 million to the first `Option? `. Under the 5 percent. The little-endian figure, 57.4 million, is 5.4 percent of the same denominator (an estimate: the little-endian run was not traced). Under the 10 percent. The stock figure is mostly timed waits, which run to a clock, so the percentage is of that clock, not of busy work.
- **Silent gap**: the step itself is 179 to 193 ms big-endian and 294 to 319 ms little-endian against 100 ms, and the stage-two dots below break it into pieces under 37 ms on UART A (not shown on a graphical console). The stock run already has a silent stretch there, 50.9 million instructions between its console bytes at instruction 880,000 and 51.8 million (the memory test and clear), which the step lengthens to 85.6 million.
- **Warm reset**: adds the step again, 34.8 million instructions big-endian and 57.4 million little-endian. Only the PROM's re-entry (`init`, the ARCS restart slots) reaches stage two with RAM kept; an NMI never reaches post1 and a cold reset's RAM is unknown. Nothing in post1 or the firmware's start-up writes the decoded range (established, our source), but the firmware's data chunk differs after a run, so a checksum skip needs the split in section 7 rule 5. [Notebook](../notebooks/windo2.md#2026-11-29-whether-a-restart-keeps-the-unpacked-firmware-image).

What would meet it, measured offline in 12.4: leaving the 44 modules that never ran to the first prompt out of the eager stream shrinks the big-endian half's stream from 122,754 to 77,198 bytes, so about 22 million instructions (112 to 122 ms), still over, at the cost below; and the little-endian half would still decode all of the big-endian prefix. Progress output is the design's other answer, and it is built (below).

#### Progress dots (built 2026-11-28)

Stage two sends one dot to MACE UART A for every 64 KiB it decodes, after setting the port up as the firmware does (9600 baud, 8N1, FIFOs on; post1's UART test leaves it in loopback, so without the set-up nothing reaches the line). The decoder's loop calls a `tick` method of its input before each symbol (`ip27/prom/unpack/src/lzma.rs`; the IP27 unpacker keeps the empty default), and the O2 unpacker's `tick` sends the dot. Counting stream bytes in the byte reader was tried first: the call there made the decoder spill its registers, 1.7 million instructions more, and inlining it at its 22 sites cost 912 bytes of code in each unpacker. The tick costs 168 bytes big-endian and 172 little-endian (code 3,620 to 3,788 and 3,952 to 4,124) and 0.5 and 1.1 million instructions.

Measured on QEMU's o2, a pc-trace capture of the big-endian half (`tools/pack/dualgaps.py`): the step is 35,296,117 instructions (34,819,628 without dots, 1.4 percent more; Unicorn counts 35,296,119), with **5 dots and a longest silence of 7,149,559 instructions, 36.7 ms** at 195 MHz and one instruction per cycle (an estimate, as above). The first dot comes 4,787,375 instructions after the step starts and the last 5,033,126 before the firmware's first block. Little-endian (Unicorn, `dualcount.py`; not captured on QEMU): 58,431,474 instructions (57,371,699 before, 1.8 percent more), 11 dots, longest silence 7,162,825 instructions, **36.7 ms**.

`console=g` has nothing to draw on at this point: the firmware brings the display up after stage two. The dots go to UART A whichever console is chosen (a QEMU run of the image with `console=g` shows the 5 dots on UART A and nothing else on it), and the screen stays dark until the firmware's badge, as it does under SGI's image, whose length of dark screen was not measured. Drawing progress on the screen was spiked and is no-go, below. The silence the stock run already has around this step (50.9 million instructions, its memory test and clear) is untouched and is not progress output.

#### Progress on the screen (spiked 2026-11-29, no-go)

A throwaway prototype of the smallest display bring-up in stage two (GBE timing, frame DMA, gamma ramp and a three-entry palette, a bar of fills along the bottom advanced at each dot, and a quiesce that puts CTRLSTAT, the dot clock, the timing counter's freeze and frame control back before the firmware starts) was measured on QEMU's o2 against four criteria, all required. Everything is the model or a byte count; nothing ran on hardware.

| Criterion | Limit | Measured |
|---|---|---|
| Bytes added to each unpacker | 1,024 | **1,644 big-endian, 1,880 little-endian** (3,788 to 5,432 and 4,124 to 6,004). Fails |
| Requests against SGI's image after the unpacker, big-endian, console=d | no new divergence | identical, 1,152,307 requests, 1,324 RAM stores, 477 console bytes, with `divergences-dual.txt` unchanged. Passes |
| Firmware menu on console=g | screendump equal with and without the bar | the same `sha256` prefix `c1b77177eeae` for SGI's image, the dual image without the bar and with it, on both byte orders. Passes |
| Added instructions against [section 7](#7-no-visible-decode-delay) | 5 percent big-endian, 10 little-endian | +12.8 million: 48.1 million, 4.55 percent, big-endian (captured); about 71 million, 6.7 percent, little-endian (estimate, not captured). Passes. Longest stretch without a dot or bar step 88 ms at 195 MHz, up from 36.7 |

**Decision: no-go. The dots on UART A stay.** The bring-up alone is 1,140 bytes big-endian and 1,288 little-endian, and the prototype still fixes the timing at 1280 by 1024 at 59.94 Hz where the firmware reads the monitor's EDID, skips flat panels and does not time the 192 KiB of uncached stores it needs for the black tile and the bar. A bring-up that did those would be larger, not smaller. The 12.8 million added instructions are waiting on the CRIME timer (the PLL, the blank and frame waits), so a smaller bring-up would not shorten them. The little-endian build also overflows the staging slot. [The notebook entry](../notebooks/windo2.md) has the register sequence, the per-function bytes and the comparison output. What would reopen it is a higher byte limit, 1.6 to 1.8 KiB of the free flash plus the monitor choice, or a display bring-up the firmware shares with stage two.

The comparison holds, big-endian half against SGI's image (`promtrace.py diff --ram --whole-run`): requests identical (1,152,307), RAM stores identical (1,324 records), console identical (477 bytes). `divergences-dual.txt`'s `skipours` range now covers the unpacker's code including its UART set-up and dots, and `skipours` drops the console bytes that code writes as well as its requests (a change to `tools/compare/promtrace.py`, with a test), so the dots are the only console bytes not compared.

### 12.4 Overlays: the cross-match loss (measured: `o2overlay.py`)

Cold means no translation block of the console=d run to `Option? ` touched the module (the capture of the big-endian half): 44 of 90 modules, 129,040 bytes of big-endian code and 149,052 little-endian. Cut out of both images and stored apart:

| | Bytes |
|---|---|
| One stream, no overlays | 192,228 (little-endian with `nt-arc`) |
| Hot stream, both halves | 137,442 |
| Cold code, one overlay holding both halves | 83,661 |
| Cold code, an overlay per half | 100,366 |
| **Overlay penalty**, one overlay for both halves | **28,875** |
| **Overlay penalty**, an overlay per half | **45,580** |

A single overlay that pairs the halves recovers 16,705 of the 45,580 an overlay per half loses, and still costs 15 percent of the stream. The biggest cold modules are `arcs_loader` (15,576 bytes of big-endian code), `gui_toolkit` (15,172), `scsi_tape` (13,996) and `menu_actions` (10,992). Overlays that run (modules decoded on first call) were **not built**: the cold modules' entry points are reached from the menu loop, the SPB vectors and the toolkit's function pointers, and a call hook for each is a change to the big-endian firmware's code that this prototype did not make. The one overlay that does run, the ARC layer, has a single entry (`nt_arc::start`).

### 12.5 What booted

- **Big-endian half, against SGI's stock image on QEMU's o2** (console=d, AutoLoad=No, to `Option? `, `promtrace.py diff --ram --whole-run`): `requests: identical, 1152307`, `ram stores: identical, 1324 records`, `console: identical, 477 bytes`, with the firmware at -Oz and again at -Os. Declared divergences, `ip32/prom/divergences-dual.txt`: the unpacker's cache write-back and invalidate requests (`skipours`), and the value of the audio chime's ring-position write, 0x1f300050 (`reqval`): the loop that makes it paces on the CRIME timer, and the unpack step moves every later instruction by its own count, a phase the 66.67 MHz timer sees as a different tick. Without that line the first divergence is that write, 0x550 against 0x530 at -Oz and 0x310 against 0x330 at -Os, in a run that is otherwise identical. The write itself, its width and its place still compare. The flash reads of the copy and the RAM stores outside the contract page are outside the comparison as before.
- **Little-endian half, `tools/bootcheck/boot o2-prom-desktop` with `PROM_DUAL=1`** (QEMU `-cpu R5000,big-endian=off`): passes, to the desktop with System Properties and Windows NT Diagnostics open, with the ARC layer stored packed ([notebook](../notebooks/windo2.md)). An earlier run with the layer raw passed too.
- **Shared MIPS assembly unpacker (`crates/prom-unpack`) and unified host packer (`tools/shoji-pack`), 2027-01-02:** O2 stage two now links `crates/prom-unpack` (`shjp_decode_mips`, 2,840 B; stage two is 3,296 B BE and 3,648 B LE, down from 3,788 B and 4,124 B) and decodes either plain LZMA1 (`0x00`) or SHJP v1 (`0x01`). `tools/pack/dualpack.py` still packs plain LZMA1 (`dualcount.py`: 37.09M BE / 3.51%, 60.64M LE / 5.74%, 37.3 ms max silence). `o2-prom-dualboot`, `o2-prom-irix` and `PROM_DUAL=1 o2-prom-desktop` all pass on QEMU 11.1.90-24 ([notebook](../notebooks/windo2.md#2027-01-02-shared-mips-assembly-unpacker-in-o2-stage-two)). On the 393,212-byte stock O2 firmware, `tools/shoji-pack --elite` packs SHJP v1 to 141,386 bytes (2.877 bpb) and stage two decodes it in 46.17M instructions (4.37% of stock boot).
- Not run: the R10000 module (`o2-r10000-prom-desktop`), the little-endian half's request comparison, warm resets through the shifted re-entry, hardware. The dual-order start block rests on the model's byte reading of flash words.

## 13. A MIPS-aware transform before LZMA (measured 2026-11-28, no gain)

The idea: cut each instruction word into its fields (opcode, register numbers, 16-bit immediates, 26-bit call targets), put each kind in its own stream, and LZMA each stream with its own lc, lp and pb, so every model sees one kind of thing. `tools/pack/elite/` holds the transform (`mipsplit.py`, reversible on any input), the measurement (`measure.py`) and the inverse built for the O2's big-endian target and run under Unicorn (`decode/`, `decode_cost.py`). **It does not beat plain LZMA at lc 1, lp 2, pb 2 on any input.** Same inputs as the rest of this page (SGI's IP27 6.156 and IP35 6.210 PROMs, the monitor ELF nested in the IP27 PROM) and the O2 firmware built from shoji `ceb4c461` in both orders. All words of the range are treated as instructions unless a row says runs.

| Input | Raw | Plain LZMA | Full split, best plan | Detected code runs, full split | One cut moved out, best tuned, bytes against plain | Branch offsets out, one setting (lc 1, lp 2, pb 2) for both streams, bytes against plain |
|---|---|---|---|---|---|---|
| O2 firmware code, big-endian -Os | 298,608 | 98,332 | 105,375 (+7.2%) | 106,509 (+8.3%) | **-339** (branch offsets) | +87 |
| O2 firmware code, big-endian -Oz | 298,608 | 92,918 | 99,040 (+6.6%) | 99,955 (+7.6%) | **-324** (branch offsets) | -88 |
| O2 firmware code, little-endian -Oz, swapped | 298,608 | 98,357 | 105,693 (+7.5%) | 106,627 (+8.4%) | **-541** (branch offsets) | -151 |
| IP27 CPU PROM `0x0`-`0x5b000` | 372,736 | 150,622 | 159,942 (+6.2%) | 160,745 (+6.7%) | **-576** (branch targets absolute) | +212 |
| IP27 CPU PROM, all but the monitor stream | 564,152 | 196,826 | 229,773 (+16.7%) | 208,149 (+5.8%) | +890 | +5,531 |
| IP27 monitor ELF, nested copy | 741,484 | 263,915 | 304,642 (+15.4%) | 281,069 (+6.5%) | +1,606 | +4,193 |
| IP35 CPU PROM code `0x400`-`0x8bbb0` | 571,312 | 211,112 | 242,625 (+14.9%) | 222,841 (+5.6%) | **-361** (branch offsets, runs only) | +2,173 |
| IP35 CPU PROM, all but the monitor stream | 820,240 | 238,866 | 280,372 (+17.4%) | 251,659 (+5.4%) | +305 | +6,977 |

Bytes of raw LZMA1 (nice length 273), each stream at its own best of 36 settings, plus 3 bytes of length a stream and the code-run table (254 to 1,273 bytes). "Plain" is the smaller of the stored and the word-swapped view for the little-endian build. The last two columns cut only one field kind out of the words and leave them four bytes each (call targets, branch offsets, `lui`, load and store offsets and the other immediates were each tried); the first of them is the best cut's change.

What came out:

- **Splitting is 5 to 30 percent worse.** The full split with registers left in the opcode stream is the best of eight layouts: 6.2 to 7.5 percent worse on the three O2 builds and the IP27 range that is 99 percent code. Registers in three streams is 21 percent worse, 16-bit immediates in byte halves 23 to 24 percent. A split throws away what LZMA does well on code: matches over whole repeated instruction sequences, and the link between an opcode and its registers and offset. Detecting code runs (a word-level test for reserved opcodes, impossible function codes and four-byte text) recovers most of the loss on mixed ranges (from +15 to +17 percent down to +5.4 to +6.5) but not all of it.
- **Cutting one field out is within noise.** Branch offsets leave 324 to 576 bytes (0.3 to 0.55 percent) on code-only ranges and cost bytes on mixed ones. Call targets cut out lose 0.9 to 2.5 percent as absolute addresses and 3.8 to 9.6 percent relative: the compiler repeats `jal` words, and LZMA already matches them.
- **Rejected variants, measured on the O2 -Oz code** (plain 92,918): per-opcode streams of register and immediate records +8 to +11 percent; byte-aligned records, with and without jump targets inline, +10 to +11 percent; branch targets absolute instead of relative offsets 0.7 percent worse on the O2 code, either as a cut (93,280 against 92,594) or in the head split (99,726 against 99,040), though 48 bytes better on the IP27's first range; load and store offsets as deltas from the last offset on the same base register +2.1 percent; words rotated or swapped before LZMA +0.3 to +3.7 percent.
- **The pair shares as before.** What the little-endian code costs after the big-endian code (*r*) is 0.622 plain, 0.605 with the full split and 0.626 with branch offsets out; at -Os against -Oz 0.798, 0.805 and 0.808. The pair as a whole is 5 to 7 percent bigger with the full split and 0.4 to 0.6 percent smaller with branch offsets out (879 and 629 bytes). The transform finds no cross-order sharing that LZMA missed.

Decoder, built for the O2's big-endian target at `opt-level = "z"` and run in Unicorn on each input above, output checked equal (instructions counted per translation block, as `dualcount.py` does; the little-endian inverse is the same code, not built):

| | Code bytes | Instructions per output byte, input range of the rows above |
|---|---|---|
| LZMA decoder, one setting (`lz122`, `lz111`) | 3,548 each; every further lc, lp, pb is a full second copy | plain 87 to 118 |
| Inverse of the full split | 344 | 106 to 131 (+13 on the O2 -Oz code, +25 on the mixed ranges); the inverse alone is 32 to 34 a word |
| Inverse of the branch-offset cut | 104 | 94 to 122 (+3.6 to +6.5); the inverse alone is 14.4 to 14.8 a word |

At 195 MHz and one instruction a cycle (the figure `dualcount.py` uses) the O2's big-endian -Oz code decodes in 142 ms plain, 148 ms with branch offsets out and 163 ms with the full split. The full split needs six streams at six settings, or one setting for all (+0.6 to +0.9 percent, the "one setting" sizes in `measure.py`'s output), which is why the table's decoder rows count one LZMA copy.

**Verdict.** Not worth building. The best case saves 324 to 576 bytes on code-only ranges, which is under 0.6 percent, goes away when one LZMA setting serves both streams (-151 to +212), and does not cover the 3,939 bytes the IP27 lacks at *r* = 0.79 ([section 1](#1-the-answer-per-machine)); the full split costs 6 to 17 percent. Plain LZMA at lc 1, lp 2, pb 2 stays the codec. What the transform did not try and a context-mixing coder would need: calls as an index into the function-entry table, `lui` and `addiu` pairs joined into one address, and a model that conditions an offset on its base register. Not measured: the IP35 monitor, data sections, and hardware or QEMU run time.

## Sources

[ip27-compressed-prom](ip27-compressed-prom.md), [authentic-firmware section 11](authentic-firmware.md#11-two-firmwares-in-one-flash), [chain-load](chain-load.md), [prom-boot-art](prom-boot-art.md), [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md), [D-0032](../decisions/D-0032-flash-erase-safety.md), [prom-rebuilds](../plans/prom-rebuilds.md), `ip27/prom` (`README.md`, `functions.txt`, `executed.d/s6.txt`, `unpack`), `ip32/prom`, `ip35/prom/README.md`, `crates/nodeflash/README.md`, the spec of package aq ([spec-ip27prom-aq](../research/specs/spec-ip27prom-aq.md)). IP27 PROM Technical Reference 108-0170-001 pp. 2-7, 4-18, 4-21, 5-1. NEC VR10000/VR12000 User's Manual U10278EJ4V0UM p. 221. chips `c09ef8ec`: `devices/baseio/README.md`, `platforms/ip35/boot-flash.md`.

Outside the repository, read on the web and not held in the Library: IEEE Std 1275-1994 (Open Firmware) on FCode's token and byte-order rules ([archive.org copy](https://dn790006.ca.archive.org/0/items/ieee_std_1275_1994_standard_for_boot_initialization_configur/ieee_std_1275_1994_standard_for_boot_initialization_configur.pdf)), [Luckow et al., 2016](https://kasperluckow.com/papers/ccpe2016.pdf), the 1996 [Microprocessor Report on picoJava](https://www.ardent-tool.com/CPU/docs/MPR/19961028/101407.pdf) and [Lefurgy et al., CSE-TR-342-97](https://www.eecs.umich.edu/techreports/cse/97/CSE-TR-342-97.pdf), for the bytecode and compact-code density figures. The figures were taken from search summaries of those pages, not read in full.
