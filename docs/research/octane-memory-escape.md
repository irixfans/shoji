# Windows NT 4.0 for MIPS on the Octane: is there a way around the missing RAM below 512 MiB?

Status: research note, unreviewed. No code was built or run. It reads the
unpublished datasheet notes, the reverse-engineering repository, public driver
sources, the QEMU HEART model and the shipped NT binaries (static reading
only). It narrows one blocker of the [Octane feasibility
note](octane-feasibility.md) (B2); it does not touch byte order, which is
that note's other blocker.

Revisions: the run tool; QEMU `sgi-origami` `31bd5b20a13` (read with
`git show`, no checkout edited); chips `738d9874` (`origin/main`).

Ratings: **established** (a published specification or a measurement on the
owner's Octane2 states it), **observed** (a shipped binary or the model's
source shows it, address given), **software expectation** (a public driver or
shipped code assumes it), **inferred** (follows from cited facts, nobody
states it), **unknown**.

## Verdict

| # | Route | Verdict |
|---|---|---|
| 1 | HEART places a bank at physical 0, or widens the low alias | **No known mechanism.** Nothing in any held source describes one, and the one measured fact (a 16 KiB window) points the other way. One narrow wrap hypothesis exists and only hardware or a HEART specification can test it. Not usable as a plan. |
| 2 | A relocatable or older loader | **Dead end.** Every NT/MIPS loader from 3.1 to 4.0 links at KSEG0 `0x80600000`. The problem is not the loader's link address, it is that the loader and kernel convert page numbers to KSEG0 addresses everywhere. |
| 3 | TLB tricks | **Not viable.** KSEG0 and KSEG1 are hard-wired to physical `0` to `0x1fffffff`. |
| 4 | Binary patches to loader and kernel | **Not a minimal patch.** It is a memory-manager port: hundreds of KSEG0 sites, plus the kernel's own text. Reject. |
| 5 | (Added) A labelled emulator-only widening of HEART's low alias | **Viable, smallest, in emulation only.** Machine-side change, no core QEMU change, NT loader and kernel unmodified. Not hardware-faithful and must say so. |

**Overall.** There is no hardware-faithful way through that any source we hold
supports. In emulation there is one cheap way: make the low alias of SDRAM
larger, labelled as a non-hardware option. The exception-vector copy is not
the problem: it fits inside the 16 KiB window that already exists. The
problem is the loader at 6 MiB, the loader's heap, the kernel image, the page
frame database and every page the kernel reaches through KSEG0.

## 1. HEART memory configuration

### What is known

| Fact | Source | Rating |
|---|---|---|
| RAM sits at physical `0x20000000` and up on the Octane and Octane2. | OpenBSD `ip30.h`, Linux `mach-ip30/spaces.h` (via the unpublished `ip30-heart` datasheet note and the unpublished `ip30-machine` datasheet note) | software expectation |
| The owner's Octane2 reads bank descriptor 0 as `0x81470000`: valid, base field 0, 256 MiB. Base field 0 therefore corresponds to RAM at `0x20000000`. | the unpublished `ip30-machine` datasheet note "HEART low memory", [octane-feasibility.md](octane-feasibility.md) section 2.1 | read established; decode software expectation |
| The descriptor has a 9-bit base in 32 MiB units, a 6-bit size field and a 3-bit density. | Linux `heart.h`, OpenBSD `xheartreg.h`, chips chips `devices/heart/README.md` | software expectation; "no HEART specification is held" |
| The base is relative to `0x20000000`, not absolute. The shipped 6.5.30 PROM writes the temporary descriptor `0x81bf0040` (base `0x40`) and probes it through uncached `0x90000000a0000000`, that is physical `0xa0000000` = `0x20000000 + 0x40 * 32 MiB`. The 6.5.30 kernel computes end of memory as `0x20000000` plus the summed sizes. | the unpublished `ip30-prom-memory-binary-20260927` research note; ip30-heart.md "Banks larger than 256 MiB" | observed (shipped PROM and kernel disassembly) |
| The 6.5.30 PROM compacts banks from base `0x40` upward in 32 MiB units and then removes `0x40`, so the lowest final base is 0. It never writes a base that could land below `0x20000000`. | same | observed |
| The only RAM below 512 MiB is a 16 KiB window at physical 0. A word stored at `0x3000` reads back, `0x3ffc` completes, `0x4000` is a data bus error, and an uncached read at `0x20003000` is a data bus error. | the unpublished `ip30-owner-low-window-prom-capture-20261027` research note via ip30-machine.md | established for the owner's Octane2 (HEART revision F, 256 MiB) |
| The window shares bytes with the first 16 KiB of the bank at `0x20000000`. | ip30-machine.md (the datasheet's support includes IRIX source findings this note did not open, plus a 6.5.30 diagnostic audit) | inferred |
| No register in the chips census, the Linux/OpenBSD headers or the PROM's HEART accesses controls the window or its size. The census covers 41 registers, with MEMCFG0 to 3, MEM_ARB, SDRAM_MODE, MEM_REF and MODE as the memory-related ones. | chips `devices/heart/registers.md`, README | observed (absence in the census; the census reads only registers the shipped code touches) |
| Behaviour with 512 MiB or 1 GiB DIMMs (an alias at `0x40000000` or `0x80000000` has been suggested) cannot be tested on a 256 MiB board. | ip30-machine.md | unknown |
| No HEART specification is held. The OCTANE Technical Report gives population and architecture but no address map or alias rule. | the unpublished `ip30-heart-public-sources` research note | established (absence in the Library, as that note searched it) |

### What the model does

QEMU `sgi-origami` `hw/misc/sgi-heart.c`: the bank address is
`HEART_RAM_BASE (0x20000000) + (descriptor & 0x1ff) * 32 MiB` everywhere
(`heart_map_bank`, line 908 on). The low window is `sdram_base`, a
`HEART_SDRAM_BASE_SIZE = 0x4000` alias of unit view 0 of whichever bank has
base `0x20000000`; it faults when none does (observed, source). The Octane
machine maps it at physical 0 and overlays a 16 KiB guard that faults at
`0x20000000` (`hw/mips/sgi/octane.c`, lines 765 to 785). Every model choice
here is rated approximated by ip30-machine.md, not measured.

### The one wrap hypothesis

The base field is 9 bits at 32 MiB, so descriptors can name addresses up to
`0x20000000 + 0x1ff * 32 MiB`, about 16.5 GiB. Large Octane2 configurations
need at least 34 address bits (4 banks of 2 GiB from `0x20000000` end at
8.5 GiB; the owner's guide 007-4207-002 allows 8 GiB, established; the
architecture of how HEART reaches that is unknown). If HEART formed the
bank address as `0x20000000 + base * 32 MiB` modulo 2^34, any base of
`0x1f0` or above would land at physical 0 and up. This is arithmetic on a
guess about the adder width, not evidence. No source says HEART wraps, no
source says it does not, and nothing the shipped PROM or kernels do would
exercise it (they never write such a base). A discriminating measurement
needs the owner's Octane2 (write a descriptor, read physical 0) or a HEART
specification. The project's hardware-test rules apply: no such test is
proposed here. Rating: **unknown**.

Even if it worked, the result would be a bank mapped at 0 *in addition to*
HEART's 16 KiB window, whose precedence is also unknown, and the PROM would
have to be replaced to write the descriptor. The emulator cannot settle it:
the model would implement whichever rule we choose.

### Verdict on route 1

No faithful way exists on present evidence. Do not plan around hardware that
places RAM at 0. A wrap or a larger alias is possible in the abstract and
completely unmeasured.

## 2. Loader relocation

Binaries: `NTWKS40A.iso` `MIPS\OSLOADER.EX_` (an MS cabinet; unpacked
SHA-256 prefix `b906a56cdaf1c535`), `MIPS\SETUPLDR` (`2b0b64ea87d69090`) and
`MIPS\NTOSKRNL.EXE` (`538c47cc8173a109`), checked against the hashes in
[nt4-mips-requirements.md](nt4-mips-requirements.md). Older loaders came from
`WINDOWS_NT.iso` (NT 3.1, MIPS and x86 media), `WORKSTATION.iso` (3.5) and
`NTWKS351.iso` (3.51) in the same mirror directory. Headers were parsed with
a small script; the loader text was disassembled with
`mips64-linux-gnuabi64-objdump -m mips:4000 -EL` in the `re-toolchain`
container.

| Image | Format | Link base | Relocations | Rating |
|---|---|---|---|---|
| NT 4.0 `OSLOADER` | MIPSEL ECOFF (magic `0x166`, flags `0x103`: relocation info stripped) | text `0x80600000`, entry `0x8060091c` | none: `nreloc` is 0 in all six sections | observed |
| NT 4.0 `SETUPLDR` | same | `0x80600000`, entry `0x806017f0` | none | observed |
| NT 3.51 `OSLOADER` (`76ce7d30b76e9026`) | same, flags `0x107` | `0x80600000` | none | observed |
| NT 3.5 `OSLOADER` (`a1fc44e0062c241b`) | same, flags `0x8187` | `0x80600000` | none | observed |
| NT 3.1 `OSLOADER.EXE` (`9dc5d81634349c77`) | same, flags `0x818e`, no symbols | `0x80600000` | kept: section headers count 2,382 relocation entries on `.text`, 139 on `.rdata`, 93 on `.data` (types not decoded) | observed |
| NT 4.0 `NTOSKRNL.EXE`, `HALR98B`, `HALFXS` | PE, machine `0x166`, `.reloc` present | `0x10000`, `0x80010000` | yes | observed |

So the answer to "is the osloader really non-relocatable" is: NT 4.0, 3.51
and 3.5 loaders carry no relocations and use absolute addressing; only the
NT 3.1 loader keeps relocations, and the ARC convention (the firmware
honours the ECOFF link address) never uses them. The kernel and HAL are
relocatable and the loader does relocate them, but only within KSEG0 (see
below).

Relocating the loader would not help even if it were possible, because of
what the loader does with memory. In `BlMemoryInitialize` (`0x806029cc`) it
reads the SPB at `0x80001000`, calls the firmware's `GetMemoryDescriptor`
(vector offset `0x48`), locates the single `LoadedProgram` descriptor, finds
the free descriptor that ends where it begins (or the first free block of at
least 24 pages), and forms its heap as
`((base + count - 24) << 12) | 0x80000000` (`0x80602b6c` to `0x80602b84`).
Every address the loader hands the kernel is built that way (observed;
listing at the cited addresses, and [nt4-mips-requirements.md](nt4-mips-requirements.md)
section 2 for the image loader and `BlSetupForNt`). A page number of
`0x20000` or more produces `0xa0000000` and up, which is KSEG1 and reads
physical memory from 0 again. The loader has 101 `lui rX,0x8000` sites in
its text (counted, not individually classified).

Could a firmware load the loader at `0x80600000` without RAM there? No.
`0x80600000` is KSEG0, unmapped, physical `0x600000`. Absolute code at that
address can only be fetched from RAM at physical 6 MiB (inferred from the
architecture and the absolute encodings; observed that the code is
absolute).

Does an older NT build escape? All five loaders above link at
`0x80600000`; NT 3.1 differs only in keeping relocations the firmware does
not apply. No loader we hold is designed for RAM outside KSEG0 (observed
for the five; NT 3.1's x86 media and other builds not examined).

### Verdict on route 2

Dead end. A relocatable loader would still need RAM in KSEG0 for its heap and
for everything it passes on.

## 3. TLB tricks

- KSEG0 (`0x80000000` to `0x9fffffff`) and KSEG1 (`0xa0000000` to
  `0xbfffffff`) are fixed windows onto physical `0` to `0x1fffffff`. The TLB
  does not translate them (established: R10000 manual, as cited by
  [octane-feasibility.md](octane-feasibility.md) and
  [nt4-mips-requirements.md](nt4-mips-requirements.md)). No CP0 register
  adds an offset. With KX set, the compatibility segments at
  `0xffffffff80000000` are the same windows.
- The kernel runs with KX clear (observed: startup writes Status `0x20000000`,
  `0x12264c`). It has no 64-bit address space to use.
- The kernel's page table, PCR and system space are mapped (KSEG2/3) and
  could be pointed at RAM at `0x20000000` through the TLB. But that is
  already how all mapped memory works. The kernel image, the exception
  vectors' targets, the loader heap, the PFN database, the initial pool and
  the zero-page and copy-page helpers use KSEG0 (section 4). A trick would
  have to give KSEG0 a different meaning, which the CPU does not allow.
- An emulator could do it by editing the MIPS target's address translation.
  That is core QEMU and the project forbids touching it; see route 5 for the
  machine-side alternative.

Verdict: not viable on this CPU, in emulation or on hardware.

## 4. Binary patches to run with RAM only at `0x20000000`

Facts that bound the work (all observed unless marked):

- The kernel copies its four exception handlers to `0x80000000`, `0x80000080`,
  `0xa0000100` and `0x80000180` and stores `0xbfc00300` at `0xa0000400`
  (`0x122a0c` to `0x122ae8`; the copies are 56, 88 or 108, 32 and 568
  bytes). All fit below `0x404`. **The 16 KiB window already covers the
  vector copy and the SPB at `0x1000`.** So the kernel's copy of exception
  vectors to physical page 0 is not the blocker.
- The kernel image is relocatable PE (`.reloc`, base `0x10000`) but the
  loader maps it at `0x80000000 | physical` where the physical page is its
  preferred `ImageBase & 0x1fffffff` or the next free block. Its code runs
  from KSEG0; the general exception handler at `0x80000180` must reach it
  (inferred).
- Memory manager initialisation (`0xc7864`) takes the PFN database from the
  largest free descriptor whose last page is below `0x20000` (the test is at
  `0xc7b14` to `0xc7b78`; `lui a2,0x2`), forms its address as
  `0x80000000 | (page << 12)` (`0xc7f04`), and bugchecks `0x7d` below 1024
  free pages (`0xc7ba8` to `0xc7bc0`). What it does with no descriptor below
  512 MiB was not traced (unknown; the loader hand-off run below would show
  it).
- Counts of `lui rX,0x8000` in the 4.0 images: 234 in kernel `.text`, 23 in
  its `INIT` section, 101 in the loader. These include SPB and ARC uses and
  were not classified; they bound the scale, not the patch count. HAL and
  driver sites are not counted.

What a patch would have to do:

1. A new KSEG0 meaning for the loader heap, the loader's image placement and
   every `page << 12 | 0x80000000` conversion in the loader. There is
   nowhere to put loader code: it links at physical 6 MiB.
2. Run the kernel's own text and handlers from mapped memory, or keep them
   in the 16 KiB window. The window is 16 KiB; `ntoskrnl` text alone is
   about 1 MB (the `.text` section is `0xee1c8` bytes).
3. Replace the PFN-to-virtual mapping for the PFN database, zero page, copy
   page, MDL and pool initial mapping with a mapped one, and repoint the TLB
   refill template so mapped pages carry a PFN offset of `0x20000`.
4. Do the same in the HAL (`HalZeroPage`, cache maintenance by physical address,
   DMA address translation) and in any driver using KSEG0 conversions.

Judgement: size is large (hundreds of sites in three images, plus a new
kernel-text residency scheme), risk is very high (a silent wrong address in
a memory-manager path), and the result would be a fork of NT the shipped
drivers do not match. It is a port, not a patch. **Reject.** The same effect
is available without touching NT through route 5.

## 5. Added route: labelled emulator-only wider low alias

Make the model's processor-visible alias at physical 0 larger than 16 KiB,
behind a named non-hardware option, leaving the bank at `0x20000000` and the
guard there unchanged.

- Machine-side only: `HEART_SDRAM_BASE_SIZE` (`include/hw/misc/sgi-heart.h`)
  is the alias size and `sdram_base_views[bank]` aliases unit view 0 of the
  bank (`sgi-heart.c`, line 1358). That view is 32 MiB (`HEART_UNIT`), so a
  one-constant change reaches 32 MiB. Larger needs the alias to point at
  `backing[bank]` directly, a few lines more, and loses the model's ECC
  overlay for those accesses exactly as the 16 KiB window already does
  (documented in ip30-machine.md). No core QEMU file is involved.
- The ceiling is `0x0ff00000`, where HEART's registers sit
  (`OCTANE_HEART_REGS`), about 255 MiB. Everything NT needs for a first boot
  (loader at 6 MiB, heap, kernel, HAL, PFN database for a small machine) fits
  in 32 MiB. NT's own minimum is 4 MiB free (`0x400` pages).
- NT's loader and kernel run unmodified: RAM is where they expect it, below
  512 MiB, starting at physical 0, with the SPB at `0x1000` and the loader at
  6 MiB.
- Firmware (our own ARC layer) must present only the aliased range as free
  memory and mark `0x20000000` plus the alias size as unavailable, because
  both address the same bytes. Memory above that is reachable only through
  mapped pages (the kernel accepts it; see requirements note section 2).
- DMA: a bus master addressing `0x20000000` and the processor addressing the
  alias see the same bytes in the model (ip30-machine.md, "Hardware facts" and
  "Model"). The Bridge direct window adds `0x20000000` to the address
  (OpenBSD; datasheet "Proposed PCI DMA path"). An NT HAL for the Octane
  would translate a low physical page `p` to `p + 0x20000000` for DMA. That
  is a HAL design point, not a model problem.

Fidelity: **not hardware-faithful.** It states a capability (a large RAM
alias at 0) that no evidence gives the hardware. Name the option so it
cannot be mistaken for HEART behaviour, document it in the QEMU manual page
with rating "approximation", and require a discriminating test before any
claim about the real board. This follows the project's rule on
approximations. It answers one question only: what in NT breaks next once
RAM exists at 0, in the emulator.

## Smallest experiment

Two steps, both in the emulator; no hardware.

1. **Alias proof (a qtest-sized change).** On a scratch QEMU worktree, add an
   option that sets the low alias to 16 MiB. Test: write a word at physical
   `0x600000`, read it back from a second path (a bus-master read at
   `0x20600000` is guarded in the model, so use the bank's view or the
   RAM backing), and confirm a store at `0x4000` that bus-errored before now
   succeeds. Also confirm the default (option off) still bus-errors at
   `0x4000`, matching the owner's measurement. Production size is a few lines
   plus one qtest; it must pass the existing HEART qtests.
2. **NT-side run.** Reuse the spike's little-endian machinery from
   [spike-origin200-nt-path.md](spike-origin200-nt-path.md) (the Octane has
   no little-endian switch yet; that is blocker B1 and this experiment does
   not settle it). Place the NT 4.0 `OSLOADER` (flattened to `0x600000`) with
   a stub ARC vector at physical `0x1000` that returns a three-descriptor
   memory map (free to 6 MiB, `LoadedProgram` at 6 MiB, free above). Run to
   the end of `BlMemoryInitialize` and then `BlSetupForNt`. Expected, if the
   analysis above is right: the loader builds its heap at `0x80000000 | ...`
   inside the alias and reaches the kernel hand-off with no access outside
   it. Any other result is a finding about NT, not about HEART. The
   unmodified model is the control: the same stub must fault at the first
   KSEG0 store past 16 KiB.

This also tells us whether to prefer the Octane variant or the Origin 200
path, which already has RAM at physical 0 and works in the emulator for the
CPU and I/O questions (spike result 1). The memory escape is only worth it if
the Octane is wanted for its own sake.

## Open items and what would settle them

- Whether HEART can place RAM at 0 or enlarge the low alias: a HEART
  specification, or a hardware test the owner agrees to under the project's
  rules. Nothing less settles it.
- Whether the PFN-database candidate search fails as inferred: part of step 2
  (the loader hand-off) and, later, a kernel run. Not run here.
- Whether the HAL needs low physical pages for anything the alias cannot
  provide: the sibling HAL study.

## Exposure and method notes

- Sources read: unpublished datasheet notes and research notes, public driver sources
  as quoted there, chips `origin/main`, the QEMU `sgi-origami` HEART and
  Octane sources, the shipped NT 3.1 to 4.0 loaders and the 4.0 kernel
  (static disassembly in the `re-toolchain` container; scratch directory
  released at the end). No Windows Research Kernel, leaked source or raw
  IRIX source was opened.
- The two datasheets cite IRIX 6.5.7 source for some statements. This note
  read only the datasheet text, not the source, and rests on the 6.5.30 PROM
  and kernel disassembly and on the owner's measurement wherever it can.
  the unpublished `ip30-low-memory-source-facts` research note was
  deliberately not opened.
- Public Linux IP30 sources are not checked out in the chips submodule and
  were not re-read; the Linux facts above are as the datasheets cite them.
