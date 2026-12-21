# Crimson: the NT 4.0 platform layer for SGI's IRIS Crimson (IP17)

Status: on hold, design updated 2026-11-28. Design only: nothing built, nothing run, unreviewed. On hold (owner, 2026-11-27): reverse engineering and design only, no implementation. The codename is name pending.

The Crimson is not an Everest machine. Its design was split out of [sherpa](sherpa-nt-platform.md) on 2026-11-27. The page says what we know, what the route would need and the smallest proof.

Ratings are the six of QEMU's SGI manual pages, defined in [sherpa](sherpa-nt-platform.md). Nothing was measured on a machine, and the owner holds none of these machines.

Sources:

- "chips" is the chips repository at `8017530c` (`origin/main` when read, reviewed; the names reference is at `cf5a54b6` or later): `platforms/ip17/prom-software.md` (Crimson PROM 4.0.3, with the new comparison to the Everest EAROM), `platforms/everest/cpu-board.md` (the comparison's other side), `software/firmware/byte-order.md`, `references/sgi-codenames.md` and the `questions/` page for the Crimson PROM reading.
- "Crimson PROM" is part 070-081x-005, 4.0.3 of 30 April 1992.
- "Requirements" is [the NT 4.0 MIPS requirements note](../research/nt4-mips-requirements.md).
- The Crimson graphics upgrade field document, 108-7035-020.
- QEMU is the `sgi-origami` branch at `ef0dfe233d2` and iris is `main` at `19e35da33`, both read with `git grep`, not run.

Nothing here comes from IRIX source, leaked Windows source or the Windows Research Kernel, none of which was opened. chips pages that rest on firmware source are cited only for the fact, in our words, and marked software expectation.

## 1. Verdict and shape

**Plausible on the firmware side, unproven on the hardware side.** The stock PROM already does the byte-order step by design. What is missing is the IO3-class board's register knowledge, and whether a little-endian boot completes on a real board.

## 2. The machine

| Machine | Board, codename | CPU | I/O and bus | NT 4.0 | Rating, source |
|---|---|---|---|---|---|
| IRIS Crimson | IP17, name pending | R4000 or R4400 | An IO3-class board (the PROM's own warning names IO3B); not the EBus | Target | codename: name pending (the Names reference lists "Diehard 2", not yet adopted); IO3B and no IP17 board type in the Everest monitor's table: established strings and tables, "not Everest" is inferred |

**The Crimson is not an Everest machine.** It is easy to file it with the Everest, but the evidence says it is a sibling in CPU and PROM family only. The Everest monitor's board table has types for IP19, IP21, IP25, IO4 and MC3 and none for IP17; the Crimson PROM talks to an IO3-class board through its own register tables; its memory size register, console UARTs and NVRAM sit at addresses and in layouts that match nothing in the Everest monitor's map (established, both chips pages). It has its own design because it is the one shipped firmware that is aware of running little-endian (section 3), which makes it the cheapest route to prove the idea on, and because it shares the R4000 and R4400 CPU facts and the Express graphics family with the Indigo.

## 3. Byte order

| Board | What the stock software shows | Rating |
|---|---|---|
| IP17, Crimson | Reset code writes Config, reads it back and tests bit 15. On a little-endian CPU it stores the byte `1` to `0xbd800007` and carries on. It never restarts or flips the order. 137 call sites pick the little-endian one of two register tables, the PROM prints `, EL` on its banner, and its loader refuses an image of the wrong order. A monitor command, `e2endian [big\|little]`, read-modify-writes bit 2 of a byte on the CPU board at `0xbfe00000` (little-endian view `0xbfe00003`) | established for the code (chips Crimson page) |
| | That the `e2endian` bit is a non-volatile CPU-board mode store, sampled into the CPU's byte-order strap at the next reset | inferred (the name, the string "e2 endian bit"; the PROM neither reads it at reset nor triggers one) |
| | The `e2` byte is the **same bit of the same byte with the same sense** as the Everest IP19's EAROM mode stream (bit 2 of byte 0, 1 for big-endian; the command prints `big` when it is set), on a board with the same CPU. So the part is most likely a small serial EEPROM whose first bytes are the R4000's boot-mode stream, clocked in at reset, which would also explain why the PROM never reads the bit back. The Crimson's cache-size byte at offset `0x80` lies outside the 32 stream bytes, so the rest of the layout differs from the IP19's | inferred (shared position and sense; no Crimson document or part number is held, and the VR4000 manual the Everest source cites is not in the Library) |
| | What the byte stored to `0xbd800007` does: it lands in bits 31 to 24 of a system-bus status register on the I/O board's swizzle. The Everest IO4's endian register is a different part and does not explain it | unknown |
| | A warning string says little-endian I/O needs an IO3B board. A 2018 forum post says the IO3B is the "bi-endian" board with a jumper for host mode and a second for endianness. One unreferenced author, so a lead and not a source; the warning bit may be that jumper's state | established as a string; the difference between IO3 variants: unknown |

What follows from this:

1. **The Crimson is the one board with a stock, software-visible way to ask for little-endian**, and the only PROM that carries on afterwards. Its code is also built to run in either order (established for the code, not shown to boot), which is the evidence for the Everest design's case (a) ([sherpa section 5.2](sherpa-nt-platform.md#52-routes)). If the `e2` part is a mode-stream EEPROM, `e2endian little` followed by a reset is the whole byte-order step, and no flash write is involved. The EEPROM's write endurance is unknown, and the PROM writes the byte without a ready poll. Whether a little-endian boot completes on a real board is unknown: a generic R4000 emulator run of the image printed the same text in both orders and then stalled in the secondary-cache tag clear for a reason nobody diagnosed (model behaviour, not hardware evidence).

## 4. The route

**Crimson route (the simplest, the least known).** The stock PROM does the whole job in principle: run `e2endian little` at its prompt, reset, and boot a little-endian ECOFF stage from disk. The loader accepts the little-endian magics `0x162`, `0x166` and `0x142`, and `0x166` is the R4000 type NT's `osloader` uses (established; the type for `osloader` is chips' statement). No flash write and no hook. The stage must supply ARC (the Crimson PROM predates ARC: no signature, no parameter block, no firmware vector), the memory map (RAM contiguous from 0, the PROM's own megabyte at `0x500000` to `0x5fffff` is never handed to a program, so a loader at 6 MiB is clear), and every device driver. What can stop it: whether the stock little-endian boot completes, which the PROM cannot show; whether the `e2` bit reaches the strap as inferred; and the IO3 board's registers, which no page holds beyond the PROM's own accesses.

## 5. Graphics

| Machine | Heads | Source and rating |
|---|---|---|
| Crimson | Entry, Elan, XS, XS24, VGX (PowerVision), RealityEngine, Extreme | The Crimson graphics upgrade field document (108-7035-020) names them: established |

- **Crimson Express (Elan, XS, XS24)** is the Indigo's GR2 family ([graphics-gr2](graphics-gr2.md)), on a different host interface. Whether the board set is the same silicon behind a different bus adapter is unknown.

Per D-0033 and D-0036 every head gets its own display DLL and OpenGL ICD, as the [sherpa design](sherpa-nt-platform.md#6-graphics-at-the-design-level) states. For the Crimson that is a later program, after the desktop.

## 6. Emulation

No IP17 model is recorded in QEMU or iris. The Everest check searched for Everest names, not IP17, so this is unverified.

New model work is the IP17 board and an IO3B model. It is independent of the Everest models and needs its own reverse engineering.

The Crimson PROM 4.0.3 can run on a model without further reading of other machines, but the I/O board's register tables name ten and thirty addresses without layouts, so the model grows the same way: run, log, answer.

## 7. First proofs

| # | Name | Content | Acceptance on the model |
|---|---|---|---|
| 1 | The route | `e2endian little` at the PROM prompt, reset, a little-endian ECOFF stage from disk (section 4) | Needs request C-1 answered; not before |

## 8. Requests and hardware

Request to the graphics reverse-engineering notes, numbered here (it was S-2 in the Everest design). Answered in part on 2026-11-28 (chips `8017530c`, `platforms/ip17/prom-software.md`).

| # | Ask | Answer | Left, and what would settle it |
|---|---|---|---|
| C-1 | The part and location of the `e2endian` byte, what `0xbd800007` does, how IO3B differs | The byte is probably a serial EEPROM, bit 2 of byte 0, as on the IP19 (inferred). Nothing on the other two | The part number and the IO3 documents, neither held. What `0xbd800007` does, and the IO3B jumpers. An observation from any Crimson settles all of it, and the owner holds none |

No hardware test is proposed. A `printenv` and a power-on boot log from any Crimson would settle the most. Getting one is a request to the owner, not a plan.

## 9. Questions for the owner

1. **Order against the Challenge.** The Crimson has the only stock software route to little-endian and the least hardware knowledge. Do we start where the route is simplest or where the machines are most common? Both machines are on hold, so this waits for the hold to lift.

## 10. Sources and exposure

The chips pages named at the top, at `8017530c`; [sherpa](sherpa-nt-platform.md) for the Everest facts and the ratings; [graphics-gr2](graphics-gr2.md), the [requirements note](../research/nt4-mips-requirements.md); QEMU and iris by `git grep`. No IRIX source, restricted software store, leaked Windows source or Windows Research Kernel was opened. Firmware-source facts reach this page only through chips and only as facts in our words, rated software expectation.
