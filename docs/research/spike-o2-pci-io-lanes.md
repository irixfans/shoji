# Spike: where a CPU access to the O2 model's PCI I/O window lands

Status: measurement of the emulator, not of hardware. It says what QEMU's `o2`
machine does today with a big-endian and a little-endian CPU, so the windo2 HAL
and the model owner can decide what the window should do for NT.

Ratings as in the [little-endian design](../designs/o2-little-endian.md):
**observed** means a command in this note produced it, **inferred** follows from
observations, **unknown** is open. Raw outputs and the probe script are in the
evidence store, `evidence/windo2-pciio-20261123`.

## What ran

QEMU: the model session's branch `mace-pci-io-20261123` at `a4f601169793`
(a 32 MiB PCI I/O window at `0x18000000`), plus the little-endian spike
(`x-little-endian`, `x-le-regions`) ported onto it as two local commits that
are not pushed. `o2.c` had moved since the spike, so its hunks were re-applied
by hand and the `crime.c` control-register hunk merged.

- **Bytes, a real CPU.** A probe image (hand-assembled, built per byte order)
  runs on the product `o2` with the R5000 module and reads and writes the
  AIC-7880's I/O BAR (slot 1, BAR0 at port `0x1000`, I/O enable set). The AIC
  takes byte accesses only, so this covers bytes, refused widths and unclaimed
  ports. Run big-endian, little-endian with CRIME and MACE registers left
  big-endian (the approved address-invariance rule), and little-endian with
  them re-declared little-endian.
- **Halfwords and words, no CPU.** The AIC cannot take them, and the qtest card
  that can (`sgi-mace-pio-test`, ports `0x1000..` holding `a0 a1 ... a7`)
  cannot share a bus with the AICs. So a scalar little-endian access from the
  memory-transaction fixture and a target-native (big-endian) access from qtest
  stand in for the two CPU byte orders. Both go through the same
  memory-region dispatch a translated CPU access uses (inferred). The CPU run
  shows the same swap on a 32-bit MACE register (below), which is the check that
  the stand-in matches.

## Lane table (card at port base `0x1000`, port *n* holds `0xa0 + n`)

| CPU access at address `base + off` | Port reached | Value a big-endian CPU gets | Value a little-endian CPU gets |
|---|---|---|---|
| byte, off 0 1 2 3 | 3 2 1 0 (`off ^ 3`) | `a3 a2 a1 a0` | same |
| byte, off 4 5 6 7 | 7 6 5 4 | `a7 a6 a5 a4` | same |
| halfword, off 0 / 2 | 2 / 0 (`off ^ 2`) | `0xa3a2` / `0xa1a0` | `0xa2a3` / `0xa0a1` |
| word, off 0 / 4 | 0 / 4 (`off`) | `0xa3a2a1a0` / `0xa7a6a5a4` | `0xa0a1a2a3` / `0xa4a5a6a7` |

Observed. Stores mirror the loads: a little-endian CPU's halfword store of
`0x3344` puts `33` at the lower port and `44` at the next; a big-endian CPU's
puts `44` first. The card registers are little-endian, so a big-endian CPU sees
the register value and a little-endian CPU sees it byte-reversed.

So the model keeps the same port for a given CPU address in both byte orders
(`byte a ^ 3`, `halfword a ^ 2`, `word a`) and only the data differs: the wide
value arrives reversed for a little-endian CPU. That is the approved
address-invariance rule applied to the window, and it is what the window code
does with the little-endian CPU left alone, because the window's region is
declared big-endian like the CRIME and MACE registers. Whether CRIME or MACE
regions are re-declared little-endian makes no difference to the window: the
byte probes on the AIC gave identical results in all three runs.

The same swap shows on registers: a little-endian CPU's 32-bit read of the MACE
PCI error flags returned `0x00000880` where a big-endian CPU gets
`0x80080000`, and the error address `0x03300000` for `0x3003`.

## Unclaimed and refused accesses (observed, both byte orders)

- A port no BAR decodes reads all ones at the access width (`0xff`, `0xffff`,
  `0xffffffff`). MACE sets error flags bits 31 and 19 (`0x80080000`) and holds
  the lane-adjusted port of the first failing access in the error address
  register (`0x3003` for a byte read at CPU offset `0x3000`; the register keeps
  its first value until the flag is cleared). No CPU bus error. An unclaimed
  write is accepted and sets the flag too.
- Halfword, word and doubleword accesses to the AIC's I/O BAR take a bus error
  (the device takes bytes only). A doubleword access to an unclaimed port takes
  one too, and so does one to the card.

## What this means for NT's stock miniports

A stock miniport reaches its ports through scsiport, and on MIPS those are
plain loads and stores at the address `HalTranslateBusAddress` produced plus
the port offset (`READ_PORT_UCHAR(base + n)`, `lhu`, `lwu`). Nothing in the HAL
sits in that path.

- **Bytes cannot work as measured.** The CPU address `base + n` reaches port
  `n ^ 3`. No base address fixes that: the exchange within each aligned group
  of four reverses order, and an offset only shifts it. For the AIC-7880 the
  driver would read `SBLKCTL` (port `0x1f`) at CPU `base + 0x1c`, which it
  never does. The HAL cannot repair this. Observed for the placement, inferred
  for the consequence.
- **Wide accesses cannot work either** for devices that use them, because the
  little-endian CPU gets the register byte-reversed and the miniport, not the
  HAL, does the load. (The model's AIC refuses wide accesses outright, and
  whether the stock driver issues any is part of the boot run.)
- **Address invariance, applied here.** The approved rule has the HAL swap
  wide registers it reads itself, which works for CRIME, MACE and GBE because
  the HAL owns that code. It does not extend to PCI I/O space, whose users are
  unmodified binaries. The rule would need an exception for this window.
- **What the model would need** is a little-endian lane mode for the window: a
  byte, halfword or word at `base + n` reaches port `n`, and wide data arrives
  as the register value. That is what a PC-style I/O space gives a
  little-endian CPU, and it is an *approximation*, since nothing says how a
  little-endian O2 would wire the lanes (the MACE specification gives no lane
  table; the placement under a little-endian CPU stays **unknown**). The
  big-endian placement (Linux's port swizzle) would be unchanged.
- The same question is open for the memory windows, whose byte lane is also
  swapped, if a driver maps a device through memory instead.
