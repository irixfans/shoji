# IP27 CPU PROM 6.156, work package o: console hook, node printf, RAM reservations, environment setters and the enable/disable record (flash 0x54e84-0x55590)

Status: written 2026-11-24. The six functions are on main in `ip27/prom`; the rebuild described under Unverified was not
carried to main, and this page has not been checked against main's code.

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`; payload offsets = flash offsets) and the stock request
trace on QEMU's `origin200` from reset to the end of the "Copying PROM code to memory" line (4,830,142 records). Grades:
**established** = read in the instructions and checked against the trace; **observed** = seen in the trace; **inferred** = read in the
instructions only; **software expectation** = a name or meaning from public headers, the QEMU manual text or the chips pages (the chips reverse-engineering repository, separate from this tree);
**unknown**. Trace results are model behaviour, not hardware. Addresses are flash offsets; the code runs in the mapped window
(`0xc00000001fc00000 + off`) with the PROM's gp set.

## Result of reading the trace

None of the six functions runs before the end of the "Copying PROM code to memory" line (established: the slice's trace holds no
translation block that starts in 0x54e84-0x55590 except the two string routines next to the range, 0x54e20 and 0x55590). The
memory test is not here either. Of the 1,608,655 RAM stores in that trace, 97 percent come from seven functions elsewhere (0x1088c,
0x103c0, 0x10234, 0x0fed8, the memset at 0x47364, 0x05668): the fill and check loops of "Testing/Initializing memory". Every caller
of this range sits in code the trace never reaches except the main routine at 0x58c3c, whose call sites for these functions are at
0x59b28 to 0x5a244, after the banner and the memory test. They first run in a later slice.

## What the six functions are (all inferred from reading; none is observed)

| Address | Size | Name here | What it does |
|---|---|---|---|
| 0x54e84 | 72 | console poll | Calls the console descriptor's input hook, when it has one. |
| 0x54ecc | 80 | node printf | printf that prefixes the node number as its first argument to the formatter at 0x2c104. |
| 0x54f1c | 276 | reserve PROM memory | Tells the memory-map builder (0x47668) which RAM the PROM itself occupies. |
| 0x55030 | 212 | env unset | Removes one variable from a node's environment flash. |
| 0x55104 | 284 | env set | Sets one variable under the flash lock. |
| 0x55220 | 880 | log enable/disable | Records that a processor or memory banks were enabled or disabled, with a sequence number and a printed line. |

## Pointer-table entries used (read from flash through gp = `0xc00000001fce5028`, no side effect; checked against the image)

| gp offset | Value | Meaning |
|---|---|---|
| -31104 | flash `0x5dfe8` | base of the short strings: `"%d"` +368, `"Origin200Module"` +376, `"LastModule"` +392, `"0"` +1320, `"Temporarily"` +11696, `"Permanently"` +11712, `"En"` +11760, `"Dis"` +11764, `"Done\n"` +22256, `"PROM bss"` +22264, `"PROM stack/structures"` +22280 |
| -31088 | flash `0x65fe8` | base of the variable names and the record format: `"DisableMemMask"` +24888, `"CPULogSeqNum"` +24904, `"CPU"` +24920, `"DisableA"` +24928, `"MemLogSeqNum"` +24952, `"A"` +24944, `"B"` +24946, `"MemBnk(s)"` +24968, the record format +24984 |
| -31080 | flash `0x6dfe8` | base of the failure messages: `"Fatal"` +16624, `"Error"` +16632, `"Info"` +16640, `Could not setenv %s to "%s": %s` +16648, `Could not unsetenv %s: variable not set` +16720, `Could not delete %s: %s` +16768 |
| -30808 | `0x9200000001a00000` | the Hub's memory/directory register block; add the node number shifted left 32 for another node |
| -30856 | `0x9200000001800000` | another node's processor-interface registers (`PI_CPU_ENABLE_A` at +0x50, `_B` at +0x58); node number in bits 39:32 |
| -30880 | `0x9000000010000090` | the configuration block's machine-type word (non-zero on an Origin 200, observed 1 elsewhere in the trace) |
| -31056, -31032, -31064 | flash base `0xc00000001fc00000`, the image's end `0xc00000001fcdddd0`, the end of the PROM's data `0xc00000001fce9542` | used as differences |
| -29984 | `0xa800000001a00000` | the PROM's copy in node RAM (cached) |
| -30048, -29792 | `0x9600000001bd0000`, `0x9600000001c00000` | start and end of the PROM's stack and structures area |

## 0x54e84: console poll (inferred)

No arguments. Fetches the console descriptor (0x03f98, the structure the PROM keeps in a floating-point register). When the entry at
+48 is non-zero it fetches the descriptor again and calls that entry with no arguments, returning what it returns; otherwise returns
0. The two descriptors the image carries in flash leave +48 empty, so it returns 0 unless the PROM installs a hook. Callers: the main
routine (0x59b54, between two calls of 0x5862c), 0x1349c (calls it once at entry, before a timed wait) and 0x5154c. Frame 16 bytes, return address at 0(sp).

## 0x54ecc: node printf (inferred)

`(fmt, a1 .. a7)`. Stores a1 to a7 in seven doublewords at 24(sp) to 72(sp) and the low word of `fmt` at 20(sp); calls 0x5ac1c (the node
number, `NI_STATUS_REV_ID` bits 15:8; reads 0 in the stock trace) and then 0x2c104 with: the node number sign-extended from 16 bits,
`fmt` cut to 32 bits and sign-extended (so a format pointer above 2 GiB would be corrupted; SGI's callers pass flash text it
survives), the saved a1, and the address of the saved a2 as the rest of the argument list. Returns 0x2c104's result. Frame 80
bytes, return address at 0(sp). Quirk kept: the extra arguments a4-a7 are stored as they are whatever the caller left in them.

## 0x54f1c: reserve PROM memory (inferred; the registers read are established by the instructions)

`(cpu_mask)`: `a0` is a bit mask built by the caller (0x1233c, 0x2e494, main at 0x59b3c) from two calls of 0x03f80; passed through to
0x47668 as its fifth argument. Steps, in this order:

1. Node number `n` from 0x5ac1c, sign-extended from 16 bits, shifted left 32.
2. One doubleword read of `MD_MEMORY_CONFIG` (Hub offset 0x200018, through the window at gp -30808, node `n`). Bit 28, the directory
   entry format, becomes a 0/1 flag (software expectation for the name and bit: chips Hub page).
3. First region, named "PROM bss": start = the image's end (flash offset 0xdddd0) added to the RAM copy's base 0x1a00000, rounded
   up to 4 KiB, with the cached-region prefix `0x96` in bits 63:56 and `n` OR-ed in; end = the same for 0xe9542, i.e. RAM
   0x1ade000 to 0x1aea000 (48 KiB) on node 0. Calls `0x47668(name, start, end - start, flag, cpu_mask)`; a negative result returns -1.
4. Second region, "PROM stack/structures": RAM 0x1bd0000 to 0x1c00000 (192 KiB) with the same prefix and node bits. Same call; a
   negative result returns -1.
5. Calls 0x569cc (the conditional printf) with `"Done\n"`; returns 0.

The two address bounds are the pointer-table values, so a different image moves them. Frame 32 bytes: the node bits at 0(sp) and the
flag at 8(sp) are kept for the second call, `cpu_mask` in s0.

## 0x55030: env unset (inferred)

`(nasid, name, flags)`. `flags` bit 2 asks for failure messages; the open adds bit 1 (write). Calls, stopping at the first failure:
`0x1bc5c(frame, nasid, flags | 2)` (opens the node's environment flash into a 0x8c-byte state at 0(sp); a negative result is
returned as it is with no message), `0x1642c(frame, 0)` (locate), `0x16320(frame, name, 0)` (find the key) and `0x13010(frame)`
(delete the found entry). A failure of the locate or the find stores the error at 176(sp), prints `Could not unsetenv <name>:
variable not set` when bit 2 is set (whatever the error code was) and returns the code. A failure of the delete stores the code at
144(sp), prints `Could not delete <name>: <text from 0x164c4>` when bit 2 is set, and returns the code. Success returns 0. No lock
is taken here, unlike 0x55104. Frame 192 bytes. Main calls it for `ForceConsole` with flags 0 (0x59b28); the record keeper calls it
with flags 4.

## 0x55104: env set (inferred)

`(nasid, name, value, flags)`. Takes the flash lock first: `0x546b0(12, 2,000,000)`, bit 12 of `MD_PERF_CNT0` for up to 2 s (the
result is not checked), and always releases it with `0x556d8(12)` before returning. Between: `0x1bc5c(frame, nasid, flags | 2)`;
when negative, that code is the result with no message. Otherwise `name` is compared (0x4791c, zero = equal) with `"Fatal"`,
`"Error"` and `"Info"` in that order and stops at the first match; a match writes through 0x13434(frame, name, value), any other
name through 0x132e8(frame, name, value). Negative results are the error: with `flags` bit 2 it prints `Could not setenv <name> to
"<value>": <text from 0x164c4>` (0x57844 with three arguments). A non-negative result becomes 0. Returns 0 or the negative code.
Frame 192 bytes (state at 0(sp), then the saved registers). Callers: 17 functions, among them main and the record keeper.

## 0x55220: log enable/disable (inferred)

`(nasid, kind, mask, reason, temporary, enable)`: `kind` is the variable name `"DisableMemMask"` (memory banks), `"DisableA"` or
anything else, which it treats as `"DisableB"` (the two processors). `mask` is the new value of the variable (letters naming
banks, or the text the caller wants stored). `reason` is a text. `temporary` and `enable` are flags. Callers: main (0x59d80, 0x5a16c,
0x5a218) and seven other functions (0x2c394, 0x2c790, 0x45f18, 0x46790, 0x492d0, 0x4bccc, 0x4c980).

1. Work out the letters (a buffer at 32(sp), 64 bytes) and the class text:
   - memory: class `"MemBnk(s)"`, sequence variable `"MemLogSeqNum"`. When `enable` is 0 the letters are a copy of `mask`. When
     `enable` is non-zero and `mask` is NULL or empty, the letters are the variable's current value (0x58b60 into the buffer, no
     default, flags 0). When `mask` has letters: read the current value into a 16-byte buffer at 96(sp); when that read fails the
     letters are a copy of `mask`; when the value is empty the letters are empty; else the letters are the current value with every
     character that occurs in `mask` removed (a loop with 0x5566c, the string length taken again at the end of each pass, the output
     pointer kept at 280(sp)).
   - processor: class `"CPU"`, sequence variable `"CPULogSeqNum"`, letters `"A"` when `kind` is `"DisableA"`, else `"B"`.
2. Read the sequence variable into a 64-byte buffer at 112(sp) (default `"0"`, pointer kept at 208(sp)), parse it (0x55590), add 1
   in 32 bits, format it back with `"%d"` (0x581b4), store it with `0x55104(nasid, name, text, 0)` (no messages). The new number is
   the one printed.
3. One 32-bit read of the machine-type word. Zero: read `"LastModule"`; non-zero: read `"Origin200Module"`; into a 16-byte buffer
   at 176(sp), default `"0"`; parse it (0x55590) and keep the number at 224(sp).
4. `0x54924(0x5485c(nasid), buffer at 192(sp))`: the slot name text (0x5485c decodes the node's slot-identity register).
5. Print the record through 0x3d0b4(nasid, 0, format, sequence, module number, slot text, how, state, class, letters, reason) with
   `how` = `"Temporarily"` when `temporary` else `"Permanently"`, `state` = `"En"` when `enable` else `"Dis"`. The format is
   `ED: %d: /hw/module/%M/slot/%s: %s %sabled %s %s Reason: %s` followed by a newline: sequence, module (`%M` is the PROM's module
   formatter), slot, how, state + "abled", class, letters, reason. Three arguments go on the stack at 0, 8 and 16(sp) (the class, the
   letters and the reason).
6. Act on the change:
   - temporary: only when the class is `"CPU"` (compared with 0x4791c), write the doubleword 1 (enable) or 0 (disable) to
     `PI_CPU_ENABLE_A` (+0x50) for letter `"A"` or `PI_CPU_ENABLE_B` (+0x58) otherwise, in the node's processor-interface window
     (gp -30856, node bits 39:32). Memory is not touched. Returns 0.
   - permanent: when `enable` is 0, or `mask` is non-empty: `0x55104(nasid, kind, mask, 4)` and return its result. Otherwise
     (enabling, `mask` NULL or empty) `0x55030(nasid, kind, 4)` and return its result.

Notes kept from SGI: any `kind` that is not memory or `"DisableA"` is taken as processor B with no check; the enabling path stores
`mask` itself, not the letters it computed, so the printed letters and the stored value can differ; the 280(sp) output pointer is
written even though nothing else reads it. Frame 320 bytes, the saved registers s0-s8 and ra in its top 80 bytes.

## Hub registers touched

| Address | Name | Access | Where | Grade |
|---|---|---|---|---|
| `NI` 0x600000 | `NI_STATUS_REV_ID` | read, by 0x5ac1c | 0x54ecc, 0x54f1c | established (0x5ac1c is run before the banner) |
| MD 0x200018 | `MD_MEMORY_CONFIG` | doubleword read, bit 28 only | 0x54f1c | inferred; name and bit from the chips Hub page |
| MD 0x210010 | `MD_PERF_CNT0` | read-modify-write by the lock, bit 12 | 0x55104 through 0x546b0, 0x556d8 | established for the lock (run in the trace with bit 15), inferred for bit 12 |
| flash 0x90 (physical 0x10000090) | machine-type word | word read | 0x55220 | established elsewhere (read in the trace by 0x5ab14) |
| PI 0x50, 0x58 | `PI_CPU_ENABLE_A`, `_B` | doubleword write of 0 or 1 | 0x55220, temporary change | inferred; chips lists them read-only, yet the PROM writes them (packages are the named work units of the rebuild; package m's processor start-up code writes 0 to the same registers) |

## Unverified

Everything: no trace runs any of these functions, so no request, RAM store or console byte of theirs has been compared with a rebuild.
The feature-flagged rebuild this page first described (`origint/prom/src/pk_o.rs`, feature `wip-pk-o`) was not carried to main.
Main's `ip27/prom` has these functions in its domain modules instead; `fn_55220`, for example, is called from
`ip27/prom/src/klconfig.rs`. The sizes and frame figures below are for that feature-flagged version, not for main. Sizes of the Rust: 0x54e84 is exactly SGI's 72 bytes and sits at SGI's address; 0x54ecc (104), 0x54f1c (320),
0x55030 (296), 0x55104 (316) and 0x55220 (948) are larger than SGI's and use the overflow area. Frame sizes: 0x54e84, 0x54ecc, 0x54f1c
(32 with its padding), 0x55030 and 0x55104 equal SGI's; 0x55220's is larger than SGI's 320 and must be tuned before it can be
compared. Saved-register and spill slots differ (Rust saves other registers at other offsets), so the first trace that runs them will
need frame ranges in `divergences.d/o.txt`. The variadic callees 0x57844 and 0x581b4 spill argument registers the callers do not
set; whether those words match SGI's depends on the registers the Rust leaves, which only a trace shows.
The first slice whose stock trace runs one of these functions owns their proof, including any divergence ranges.
