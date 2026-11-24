# O2 PROM `firmware` segment (4.18): boot variable check

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the routine at `0x810172d8` does, in our words: it fills in the boot variables the start-up leaves unset. Written
from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`; run-time addresses, with the read-only and
data chunks 8 and 0x10 bytes later in the file than at run time, see the load map) and from running the stock routine under
an emulator on 17 scripted trees, environments and volume headers. Grades: **established** = read in the instructions and
reproduced by running the stock routine, compared with the Rust line by line; **observed** = seen in a stock console
capture on QEMU's `o2`; **inferred** = what a value or a neighbouring routine means; **not run** = read in the instructions,
no input reached it.

Rebuilt in `windo2/prom/firmware/src/boot_env_defaults.rs` (numbers in `boot_env_defaults_regs.rs`); its host test replays
`tests/boot_env_defaults_stock.txt`, recorded by `tests/record/boot_env_defaults.py`.

## Who calls it (established)

The routine takes no arguments, and its callers do not use what it returns. Its call in the stock boot is in the start-up's
init sequence (`0x81016950`, the module map's `init_firmware_services`), after the network state is cleared
(`0x81020d60`) and before the console opens (`0x81016b84`). The Rust calls it at the same place, right after
`net_clear_state`. A second `jal` to the routine, at `0x8100b0d0`, sits in code the console=d boot does not run: the trace
enters the routine once, from init (observed). The routine that holds that call is not identified.

## The variables (established)

When a variable is unset, the routine sets it as follows.

| Name | Unset, the routine sets it to |
|---|---|
| `SystemPartition` | the device path followed by `partition(i)`, `i` the index of the first qualifying partition entry; only when the header is good and an entry qualifies |
| `OSLoadPartition` | the device path followed by `partition(n)`, `n` the signed root halfword at offset 4 of the header |
| `OSLoadFilename` | the text at offset 8 of the header, copied up to its NUL |
| `OSLoader` | `sash` |

## What the routine does (established)

1. Read the four variables, in this order: `SystemPartition`, `OSLoadPartition`, `OSLoader`, `OSLoadFilename`.
2. When `SystemPartition`, `OSLoadPartition` and `OSLoadFilename` are all set, set `OSLoader` to `sash` if it is unset, and
   return. No disk is touched.
3. Otherwise find the first node of type 27 (the `rdisk` row of the ARC device table) in the configuration tree, depth
   first from the root. None: return at once, without the loader default.
4. Copy the node's path from the inventory's path builder (`0x810456e4`) into the frame, then open that path in mode 0.
   An open error: return, without the loader default and without closing.
5. Ioctl request `0x6406` (the volume header read the disk filesystem uses) into the frame's 512-byte header. A result of
   -1: close the descriptor and return, without the loader default.
6. The first word of the header must be `0x0be5a941`. When it is not, print `Warning: unrecognized volume header type.`
   and go to step 8.
7. When the header is good:
   a. `SystemPartition` unset: scan the 16 partition entries (at offset `0x138` of the header, 12 bytes each: block count,
      first block, type) in order, and take the first with a non-zero block count and a zero type. Set `SystemPartition`
      as above. No match: it stays unset.
   b. `OSLoadPartition` unset: set it as above, from the root halfword.
   c. `OSLoadFilename` unset: set it to the text at offset 8.
8. Close the descriptor.
9. `OSLoader` unset: set it to `sash`.

Steps 7a, 7b and 7c each run only when their own variable is unset, and none of them reads what another wrote. The loader
default at step 9 runs after a bad header and after a good one, but not after the early returns in steps 3 to 5.

## Quirks a rebuild keeps (established)

- The system partition's number is the scan index, and the load partition's number is the header's root halfword. They do
  not have to agree: a header whose scan finds entry 2 and whose root field is 0 gives `SystemPartition` ending in
  `partition(2)` and `OSLoadPartition` ending in `partition(0)`. The root number is the argument the call loads in its
  delay slot, so the trace of a call shows the halfword, not the scan's index.
- The root halfword is signed: `-1` prints as `partition(-1)`.
- A header with no qualifying entry leaves `SystemPartition` unset, and `OSLoadPartition` still gets the root number.
- The boot name is copied up to its first NUL. The field is 16 bytes long; nothing stops the copy at 16 when no NUL
  follows, and the Rust keeps that.
- The device path, the formatted value and the header have no bound beyond the stock frame's sizes (260, 128 and 512 bytes).
  The Rust keeps the same unbounded writes, so an overlong path overruns the value buffer and then the path buffer, as stock
  does.
- A variable that is set to the empty string counts as set: the test is for a pointer, not for text. Not run in the
  fixture.

## Frame and calls (established)

The stock frame is 960 bytes. The descriptor word, the value text (128 bytes), the path text (260 bytes) and the volume
header (512 bytes) sit at its offsets 56, 60, 188 and 448. The Rust keeps the same sizes at its own offsets. Its stack
addresses therefore differ from stock's; the RAM-store comparison decides whether that shows.

The routine calls: `getenv` (`0x81040850`), the tree accessor `GetChild` (`0x8100bfc0`), the search for a node of a given
type (`0x81046ab8`), the inventory's path builder (`0x810456e4`), `strcpy` (`0x81046c90`), the ARCS `Open` (`0x8100e900`),
`device_ioctl` (`0x81016ebc`), `Close` (`0x8100f0b8`), the console `printf` (`0x810442dc`), the libc `sprintf`
(`0x81044634`) and `strtab_set` (`0x8103aa94`), which writes the environment table. The message and name strings sit in the
read-only chunk from `0x8104c878`.

## Observed in the stock boot (observed)

On the console=d capture the routine runs once, after the network clear. The trace goes straight from the four lookups to
the tree search, so no variable was set and the search found no type-27 node: the routine returns at the search, and the
trace holds no device record from it.

## Not run (not run)

- A raw disk in the tree at this point. The inventory's path builder (`0x810456e4`) is still a stub that stops the machine,
  so the path, open, ioctl and header reads run only in the host model. If a boot ever finds a type-27 node here, the
  rebuild stops in that stub.
- Any real volume header. The host tests write their headers; no disk was read.
- The second call site at `0x8100b0d0`.
- An empty variable value (see the quirks above).

## Verification

- The fixture (`tests/boot_env_defaults_stock.txt`) holds 17 scenarios: all four set, with the loader present or missing; no
  raw disk; open failure; ioctl failure; a bad magic word; the first, the first entry and the last matching partition; no
  match; a set system partition that skips the scan; a set boot name; a set loader on the derive path; root halfwords zero,
  positive and negative; a nested raw disk; and two raw disks, where the first in depth-first order is used.
- The host test replays each scenario against the stand-ins in `src/boot_env_defaults/sim.rs`: the calls and their order,
  and the four variables afterwards. Two deliberate changes to the Rust each failed it: an unsigned root halfword, and an
  inverted type test in the scan.
- The stand-ins model the device and the environment in the host test only. The console capture on QEMU is the check that
  the call wired into the start-up changes no device request; its result is in the commit that wires it in.
