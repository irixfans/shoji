# IP30 PROM 4.17, work package a: the reset vector, its Status test and the cache-size readers

Written from the shipped 4.17 image (`IP30prom.bin` from the IRIX 6.5.30 media, sha256 `ee4722ca...`, 879,312 bytes) read as a flat
big-endian MIPS image at `0x1fc00000`, and the register fields from the R10000 manual's Config description (the chips page
[reset-byte-order](https://forge.example/owner/chips) for the Octane reads the same reset path). Grades: established (the instructions
were read), observed (the stock run did it on the model, see the [notebook](../../notebooks/prom.md)), inferred. Addresses are flash
offsets. The reset block runs through the reset-vector alias `0xffffffffbfc00000`; the cache-size readers are called from the cached alias
`0xffffffff9fc00000`.

| Address | Behaviour | Grade |
|---|---|---|
| 0x00000 | the reset vector: `j 0x3c0`, delay slot a no-op. The boot stage's table is 8-byte slots, each a `j` and a no-op: slot 0 (reset) goes to `0x3c0`, slot 1 (at `0x8`) to `0x3e0`, the boot-time exception vectors (`0x200` TLB refill, `0x280` extended TLB refill, `0x300` cache error, `0x380` general) to the code at `0x4a4`, `0x4f0`, `0x53c` and `0x588`, every other slot to `0x5d4` | established |
| 0x003c0 | no arguments, never returns. Reads Status, shifts it right 16, keeps the low five bits masked to `0x18` (Status bits 20:19, soft reset and NMI), and takes the NMI entry `0x3e0` when both are set. Any other reset jumps to `0x710`, inside the function that starts at `0x634`: the cold-reset path. Uses only `k0`; no memory is touched | established; observed (every cold start of the stock run takes the second branch) |
| 0x16ec0 | no arguments. Returns the secondary cache's size in bytes: `1 << (19 + Config[18:16])`, 512 KiB to 64 MiB for the field's eight values. Touches only `v0`, `v1` and `at` | established |
| 0x16ee0 | no arguments. Returns the primary instruction cache's size in bytes: `1 << (12 + Config[31:29])` | established |
| 0x16f04 | no arguments. Returns the primary data cache's size in bytes: `1 << (12 + Config[28:26])` | established |

The rebuild ([ip30/prom/src/pk_a.rs](../../../ip30/prom/src/pk_a.rs)) writes the two reset-block routines as hand assembly (they run with no
stack, in registers SGI's later code expects untouched), and the three readers in Rust. The Rust versions are shorter than SGI's (the compiler
folds the constants into one `lui` or `daddiu`), use `at` as SGI's do and nothing else that a caller of a C routine may not lose.

Unverified: the readers on a Config that the R10000 family does not produce (the field's top values); the NMI entry (the stock run does not
take it); a processor whose Config has no secondary-cache field.

The differential harness (`tools/ip27prom-diff/scenarios_ip30.py`, 57 scenarios: eight Status values for the Status test, the reset vector, and each
field value twice, with random other bits, for each reader) runs SGI's bytes and the rebuild's on the same scripted Config and Status.
