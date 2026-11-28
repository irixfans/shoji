# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package j: 44 more routines of the second slice

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`) and the second-slice stock trace on iris ([notebook](../../notebooks/prom.md)). Grades and address
conventions are [package a's](spec-ip24prom-a.md): established means the instructions were read, and addresses are flash offsets. Slice 2 runs from reset to the System
Maintenance Menu's `Option? ` prompt and executes 393 functions; 190 were rebuilt by package i and before, and these 44 are the next smallest of the other 203 (none over 84 bytes). What the words in the RAM block at `0xa8740000`-`0xa8748000` mean is not read here,
so the routines carry descriptive names only. All 44 run in slice 2.

| Address | Behaviour | Grade |
|---|---|---|
| 0x01e9c | Clears EntryLo0, EntryLo1 and PageMask, sets EntryHi to `0x80000000` and writes TLB entries 0 to 47 with `tlbwi`. SGI's instructions: the `mtc0` and `tlbwi` hazard words are the behaviour. | established |
| 0x0ae68 | `(n)`: 16 bits of the memory controller's word at `0xbfa000c4` (`n` below 2) or `0xbfa000cc`: the high half when `n` is even, the low half when odd. | established |
| 0x0af00 | `(a)`: `0x0ae68(a)` masked to a byte and shifted left by 24, or by 22 when the word at `0xa8740d80` is below 5. | established |
| 0x0b0a4 | Calls `0x2c284(0, 0x9fc6e2f8, 0)`; when that returns 0, calls `0x0bee8(0x9fc4c650)`. Returns the first call's result. SGI's instructions: the result is kept in a frame word across the second call. | established |
| 0x0c44c | When the word at `0xa8740db4` is not zero, sets bit 1 of the byte at `0xa0080061`, calls `0x10ab8(50000)` and writes the old byte back. SGI's instructions: the old byte is kept in a frame byte across the call and the first store sits in the call's delay slot. | established |
| 0x0c500 | When `0x0afe4()` is not zero returns the word at `0xbfbd9900` masked with `0x80`, else the word at `0xbfbd984c` masked with `8`. | established |
| 0x0c838 | Adds 1 to the word at `0xa8740e38`, then calls `0x0c778(0x2c204(0))`. | established |
| 0x0ce9c | `(p)`: calls `0x43038` with the word at `p + 92` when that is not zero, clears the table word at `0xa8740dd0 + 4 * word[p + 96]` and calls `0x43038(p)`; SGI's instructions: `p` is kept in the caller's second argument slot. | established |
| 0x0cfdc | `(a, b)`: calls `0x0e14c(a, b)` when `a` is in KSEG0 (`0x80000000` up to `0xa0000000`); `b` passes through. SGI's instructions: the return address is saved on every path. | established |
| 0x0e278 | Calls `0x0e14c(0x88000000, w)` where `w` is the word at `0xa87c7ae8`, or when that is zero the word at `0xa87c7b08` if it is not zero, else the word at `0xa87c7ae0`. SGI's instructions: the frame is made after the choice. | established |
| 0x10bd0 | Zeroes the word at `0xa87416e0`, calls `0x0be84()`, then `0x10c14(4096, 1, 1)` and `0x10c14(0, 1, 0)`. SGI's instructions: a callee saves the return address, so each call must sit where SGI's does. | established |
| 0x15a60 | Sets the 19 words from `0xa8741880` to `0xa87418c8` to `0x9fc15b04`, the word at `0xa8741884` to `0x9fc15b24`, and the word at `0xa87418cc` to 0. SGI's instructions: each address is a `lui` and a store with an offset. | established |
| 0x15b6c | Returns `0x15bf8` of the word at `0xa87418cc`, or 0 when that is not above zero. SGI's instructions: the return's delay slot restores the stack pointer. | established |
| 0x15bf8 | `(m)`: 1 plus the index of the lowest set bit of `m`, or 0 when `m` is zero. | established |
| 0x1b784 | `(a, f)`: with `r` the 336-byte record number `a & 255` from the word at `0xa8745af0`, stores 2 through the pointer at `r + 328` and 8 (`f` not zero) or 64 through the pointer at `r + 332`; returns `r`. SGI's instructions: `a` goes to the caller's first argument slot and the last store is in the return's delay slot. | established |
| 0x20930 | `(p)`: when the word at `0xa8742e50` is not zero, calls `0x21d10()` and returns 0; else stores 13 at `p + 32` and returns -1. SGI's instructions: the return address is saved on both paths. | established |
| 0x20970 | `(p)`: when the word at `0xa8742e4c` is not zero, clears the word at `0xa8742e48`, calls `0x216d0(0)`, clears the word at `0xa8742e44` and returns 0; else stores 13 at `p + 32` and returns -1. SGI's instructions: the return address is saved on both paths. | established |
| 0x216d0 | `(a)`: calls `0x217ac(0, 237)` and, when that returns 250, `0x217ac(0, a & 7)`; SGI's instructions: `a` is kept in the caller's first argument slot. | established |
| 0x22080 | `(p)`: clears the word at `0xa8740dc0`, calls `0x22a60(0x22000(p), word[p + 44], 4)` and stores the word at `0xa8740dc0` at `p + 32`; SGI's instructions: `p` is kept in the caller's first argument slot. | established |
| 0x2219c | `(p)`: clears the word at `0xa8740dc0`, calls `0x22ba0(0x22000(p), word[p + 12], word[p + 16], 0)` and stores the word at `0xa8740dc0` at `p + 32`; SGI's instructions: `p` is kept in `s0`, saved at 24 bytes in the frame. | established |
| 0x2254c | Gets a cleared 904-byte block (`0x431f0(904, 1)`), stores `0x43250(24)`, `0x43250(1)` and `0x43250(8)` at +832, +900 and +824 and returns the block; SGI's instructions: the block is kept in `s0`, saved at 24 bytes in the frame. | established |
| 0x2478c | `(p)`: 1 when the six halfwords at `p + 836` are all zero, else 0. | established |
| 0x294bc | Calls `0x29634()`, then `0x337d0(0x9fc294f8, 0x9fc502f0, 16)`; the first argument is the address of the function that follows this one. SGI's instructions: the calls sit where SGI's do. | established |
| 0x29634 | Calls `0x3df58(0xa8743ed8, 192)`, then sets the first word of each of the four 48-byte records from `0xa8743ed8` to `0xffffffff`. SGI's instructions: no callee-saved register is used. | established |
| 0x2b6b8 | Calls `0x337d0(0x9fc2b6f0, 0x9fc50be0, 4)`; the first argument is the address of the function that follows this one. SGI's instructions: the call sits where SGI's does. | established |
| 0x2cf50 | When `0x3ee0c()` is not zero and the word at `0xa8744000` is not zero, calls `0x462c0` with that word. SGI's instructions: the calls sit where SGI's do. | established |
| 0x2fe78 | `(p)`: calls `0x432bc` with the word at `p + 44`, then `0x38d50(p)`; SGI's instructions: `p` is kept in the caller's first argument slot. | established |
| 0x30044 | `(a, b, c, d)`: returns -1 when `a` is not zero or `b` is 2 or more; else zeroes the word at +0 of record `b` (24 bytes each from `0xa8745ac0`), stores `b` at +4 and returns the record. SGI's instructions: `c` and `d` go to the caller's argument slots. | established |
| 0x31120 | `(n)`: calls `0x10ab8(n * 10000)`. SGI's instructions: the multiplication is shifts and adds and the call sits where SGI's does. | established |
| 0x317ec | Copies the word at `0x9fc7c2a0` to `0xa8740dcc`, then stores `0x9fc315d0` at `0xa8745dd0` when that word is zero. SGI's instructions: each address is a `lui` and a load or store with an offset. | established |
| 0x38c10 | `(a, b, c, d, e)`: calls `0x3ce24(b, 0x9fc523d0, a, c, d, e)` and returns `b`; SGI's instructions: the arguments are copied to the caller's argument slots and `d` and `e` to the outgoing slots. | established |
| 0x3bc1c | For `i` from 0 to 19, calls `0x1046c(i)` when `0x0cef0(i)` returns zero; SGI's instructions: `i` is kept in `s0`, the bound in `s1`, saved at 20 and 24 bytes in the frame. | established |
| 0x3e1b8 | `(p, n)`: reverses the byte order of `n` words from `p`, in place. | established |
| 0x3e6c4 | Calls `0x3c960(0x9fc54210)` when `0x3bbf8(1)` is not zero, then `0x3e6b0(0)`. SGI's instructions: the calls sit where SGI's do. | established |
| 0x3ee0c | Returns 1 when the word at `0xa8747708` points to a record whose byte at +88 is 3, else 0. | established |
| 0x41f3c | `(a)`: gets a 552-byte block from `0x42ce0`; when it is not zero, links it after the head record at `0xa0001000` (the head's word at +12 goes to the block's +12, the block to the head's) and returns it, else 0. SGI's instructions: `a` is kept in the caller's first argument slot. | established |
| 0x41f88 | `(a)`: when the head record at the word `0xa000100c` is not zero, ors `a` into its word at +28 and stores `0x42020(head)` at +32; SGI's instructions: the head is kept in a frame word across the call. | established |
| 0x41fdc | `(k)`: the first record of the list headed by the word at `0xa000100c` whose word at +24 equals `k` (the next record is the word at +12), or 0. | established |
| 0x431f0 | `(n, size)`: gets `n * size` bytes from `0x42ce0` and, when that is not zero, clears them with `0x3df58`; returns the block. SGI's instructions: the product and the block are kept in frame words across the calls. | established |
| 0x432bc | `(p)`: calls `0x43038` with the word before `p` when that word is not zero. SGI's instructions: the return address is saved on both paths. | established |
| 0x441f8 | `(s)`: gets `0x441d0(s) + 1` bytes from `0x42ce0`, copies `s` there with `0x4419c` and returns the block, or 0 when none came. SGI's instructions: `s` and the block are kept in frame words across the calls. | established |
| 0x44420 | `(a)`: clears the byte at `0xa87475e0`, calls `0x44384(a, 0xa87475e0)` and returns that address when the byte is then not zero, else 0. SGI's instructions: no callee-saved register is used. | established |
| 0x449e8 | `(a, b)`: calls `0x44a38(a, &local)` then `0x44940(&local, b, b)`; SGI's instructions: `b` is kept in the caller's second argument slot. | established |
| 0x48b40 | `(a, b, c, d)`: when `a` is zero, calls `0x3dbc8(&buf, b, &slot_c)` and `0x3bb74(0x9fc553b0, &buf)` with a local buffer; then returns `0x3cc38(b, &slot_c)`; SGI's instructions: `b`, `c` and `d` go to the caller's argument slots, which the callees read as a list. | established |

Observed in the second slice: all 44 run (`ip22/prom/executed.d/s2.txt`). The stock run does not tell every path from its neighbours: changing `0x3ee0c`'s byte offset from 88 to 89 left the hybrid's trace identical, so the run never reads the record's byte (or reads equal bytes); the harness drives that path.

The rebuild ([ip22/prom/src/pk_j.rs](../../../ip22/prom/src/pk_j.rs)) writes nine in Rust (`0x0ae68`, `0x0af00`, `0x0c500`, `0x0c838`, `0x15bf8`, `0x2478c`, `0x3e1b8`, `0x3ee0c` and `0x41fdc`) and the other 35 as SGI's instructions in assembly; all 35 assemble back to SGI's bytes
(`tools/pack/asmgen.py` wrote them from the image). Sixteen of the 35 were written in Rust first and did not stay there, for three reasons:

- A callee that saves its return address stores it in RAM, so a Rust caller must make each call from the offset SGI's does. Six wrappers (`0x10bd0`, `0x294bc`, `0x2b6b8`, `0x2cf50`, `0x31120`, `0x3e6c4`) had their `jal` words at other offsets
  (`0x10bd0`'s first call 4 bytes later, for one), and the first hybrid with them diverged at RAM store 24,864 (`0xbfc10be4` stored by stock, `0xbfc10be8` by the hybrid) and then at the console. The harness stubs the callee, so it cannot see this.
- Frame words are stored too. A routine that keeps a value in a frame word across a call, spills an argument to the caller's slot or saves `s0` and `s1` stores them where SGI's compiler puts them, and the Rust version stores `s0` at another offset or the return address on one path only.
  `0x0cfdc`, `0x432bc`, `0x20930`, `0x20970`, `0x0e278`, `0x29634` and `0x44420` failed this.
- Size. `0x15a60`, `0x15b6c` and `0x317ec` are 4 to 12 bytes longer in Rust than SGI's function (a constant RAM address is a `lui`, an `ori` and a load there, where SGI's code folds the low half into the load's offset), and the overlay refuses a function that does not fit.
  A barrier on the base address to get the `lui` and offset form spilled the base to the stack and made them longer still.

The other 19 assembly routines were written so from the start: they spill arguments to the caller's slots or keep values in `s0` and `s1` or in frame words, or move Coprocessor 0 registers. The nine Rust routines are leaves or call at SGI's offsets (`0x0af00`, `0x0c500`, `0x0c838`) and keep no frame word SGI's does not.

The differential harness (`tools/ip27prom-diff/scenarios_ip24.py`) gained 214 scenarios for the 44: 91 pass (the Rust routines, whose bytes differ) and 123 are identical (SGI's bytes, so a scenario shows its reach). Every instruction of the 44 is reached by some scenario.
The mutation report (each immediate changed in turn) catches all 153 immediates of the 44. What the harness cannot check is a Rust routine's return addresses and frame stores, which only the full-machine comparison sees; `tools/pack/overlay.py` does not either.
