# O2 PROM `firmware` segment (4.18): the byte swaps and the Internet checksum

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`) and from the five stock routines run
under Unicorn against recorded inputs (tests/record/monitor_stock.py, its records in tests/monitor_stock.txt). Addresses are
run-time addresses. Grades: **established** = read in the instructions and reproduced by running the stock routine on recorded
inputs; **inferred** = what a name or a caller means; **not run** = read in the instructions, never executed by the stock boot
to the first menu prompt.

Model behaviour is not hardware. The routines touch only the memory they are given; they keep no state of their own.

## Routines

| Address | Stock range | Rust item | Grade | What it does |
|---|---|---|---|---|
| `0x81040edc` | 120 bytes | `libc_endian_cksum_fn_040edc` | established | Ones-complement sum of a buffer, seeded with a 32-bit value |
| `0x81040f54` | 24 bytes | `libc_endian_cksum_fn_040f54` | established | Swaps the two low bytes of a value |
| `0x81040f6c` | 40 bytes | `libc_endian_cksum_fn_040f6c` | established | Reverses the four bytes of a value |
| `0x81040f94` | 72 bytes | `libc_endian_cksum_fn_040f94` | established | Reverses the bytes of each word of an array, in place |
| `0x81040fdc` | 48 bytes | `libc_endian_cksum_fn_040fdc` | established | Swaps the bytes of each halfword of an array, in place |
| `0x8104100c` | 8 bytes | `caller_return_address` | established | Returns its return address (`jr ra` with `move v0,ra` in the slot); no caller |
| `0x81041014` | 8 bytes | `caller_stack_pointer` | established | Returns the stack pointer the same way; no caller |
| `0x81041028` | 20 bytes | `break_quiet` | established | Loads the address of the text `quiet` into `a0`, executes `break 1`; no caller |
| `0x8104103c` | 20 bytes | not rebuilt | established | Swaps its first two arguments and calls `memmove` without saving `ra`, so `jr ra` returns to itself and the routine spins; no caller (a Unicorn run of it did not finish) |

The stock boot to the first menu prompt never calls any of them (the module map marks all five not run), so nothing in
the slice 1 comparison exercises them. The three rebuilt ones are dead code, so the linker drops them from the image (the map marks them `~`) and `tools/promdiff` has nothing of ours to run against SGI's.

## Ones-complement checksum (`0x81040edc`)

Arguments: buffer address, length, seed. Returns a 32-bit value.

- A length of zero returns the seed unchanged, with no memory access.
- A buffer at an odd address starts with one byte taken as the low half of a halfword (the byte is added as it is).
- The rest is summed as big-endian halfwords, two bytes at a time, from the first even address.
- A final lone byte is added as the high half of a halfword (it is shifted left by 8).
- The sum is folded twice into 16 bits: add the top 16 bits to the bottom 16, then once more, keeping the low 16 bits.
- **Carry out of bit 31 is discarded.** It is not folded back in. A seed of `0xfffffff0` over six `0xff` bytes returns
  `0x0000ffef`, not the `0x0000fff0` that a true ones-complement sum would give. The recorded stock answer is the first
  case, and the Rust keeps the discard.

Recorded: 90 calls under Unicorn, 45 at an even address and 45 at an odd address (`cksum` records). Lengths 0, 1, 2, 3, 6, 8,
9, 33 and 39 bytes, odd and even, with seeds `0`, `0x1234`, `0xffff`, `0xfffffff0`, `0x80000000`. All match.
Grade: established for those inputs.

Not recorded: negative lengths. The Rust treats them as a non-zero count and reads memory; the stock routine's handling of a
negative length is unverified. Callers that could pass one are not rebuilt yet.

## Swaps

- `0x81040f54` swaps the two low bytes and returns a value whose upper half is zero. The fixture's `swap16` records include
  `0x00000001 -> 0x00000100`, and the upper bytes of the input are dropped. Recorded: 9 values.
- `0x81040f6c` reverses all four bytes. `swap32` records: 9 values, including `0x00000001 -> 0x01000000`.
- `0x81040f94 (count, array)` reverses each word of `count` words, in place. A count of zero writes nothing. Recorded for
  counts 0, 1, 2 and 5 on a 24-byte array, with the bytes after the array left alone.
- `0x81040fdc (count, array)` swaps each halfword of `count` halfwords, in place, the same way. Recorded for counts 0, 1, 2 and 5.

The Rust array routines read and write whole words or halfwords through aligned pointers. Whether the stock code requires
the same alignment was not recorded (inferred from the access width).

## Owned state and errors

None. The routines keep no state and make no allocation, and no path reports an error. What a bad pointer does was not
recorded.

## Checks

- `cargo test -p firmware` replays the recorded `cksum`, `swap16`, `swap32`, `swap32array` and `swap16array` records against
  the Rust routines (inline tests in `src/libc_endian_cksum.rs`).
- The build check and the map check cover the Rust item's address and the stock range (`address-map.d/libc-endian-cksum.txt`).
- Not checked: the net-boot and loader routines that call these, which are not rebuilt; the 4.8 copies of these routines,
  which were not checked against the 4.8 image.
