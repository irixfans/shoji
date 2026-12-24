# Origin CPU PROMs: the routines that use the TLB from the uncached alias

What the TLB routines in [`recomp/hand/ip27`](../../../recomp/hand/ip27) and [`recomp/hand/ip35`](../../../recomp/hand/ip35)
implement, from reading the 6.156 and 6.210 PROMs' code. **Established** by reading; ours run only under Unicorn.
Addresses are offsets from the load address 0xc00000001fc00000.

## The window

The PROM runs at 0xc00000001fc00000, a mapped address: two 1 MB pages, one TLB entry. Which entry answers depends on
the address space number (ASID) in EntryHi, so changing that number moves the running code to whatever the new
number's entry maps, or to nothing. Every routine here that changes EntryHi does so from the reset vector's uncached,
unmapped alias of the same flash (the low 29 bits of the address, at 0xffffffffa0000000), which no entry translates.
The caller's address is unchanged, and is fetched through the TLB again on return.

SGI's routines hold their return address in a register across the alias, or force it into the mapped window. Ours are
ordinary calls: every caller is our code, and runs mapped from the reset entry on.

## Remapping

Four routines each write one entry and leave its ASID current, so the RAM copies must hold the PROM by then.

| IP27 | IP35 | Index, ASID | EntryLo0, EntryLo1 | The window is then |
|---|---|---|---|---|
| 0x5914 | 0x5c54 | 62, 1 | 0x7f0012, 0x7f4012 | the flash, uncached, read-only |
| 0x59a0 | 0x5ce0 | 61, 2 | 0x68016, 0x6c016 | the copy in RAM at 0x01a00000, uncached |
| 0x5a1c | 0x5d5c | 60, 3 | 0x6802e, 0x6c02e | the same copy, cached |
| 0x5a98 | 0x5dd8 | 59, 4 | built from a node number | the copy at 0x01a00000 and 0x01b00000 of that node's memory, cached |

The last adds the node to both physical addresses, at bit 32 on the IP27 and bit 33 on the IP35, puts the frame number
(address bits from 12) at bit 6 and ORs in 0x2e.

The first also sets PageMask to 0x1fe000 (1 MB pages) and FrameMask (CP0 register 21) to 0. The others leave both as
they are.

## The write

All four write through one routine (IP27 0x57f0, IP35 0x5b30): EntryHi takes the window's address ORed with the ASID,
then EntryLo0, EntryLo1, Index and TLBWI. SGI's also takes the address, which its four callers give as the window; ours
takes it from where its own code is, the 2 MB pair that holds the PROM.

## The reads

TLBR overwrites EntryHi, ASID included, so both reads run from the alias and put EntryHi back before returning. Both
leave PageMask as the entry read had it.

| IP27 | IP35 | Takes | Returns |
|---|---|---|---|
| 0x5840 | 0x5b80 | an index | the entry's EntryHi, all 64 bits |
| 0x5884 | 0x5bc4 | an index and a selector | the low 32 bits of EntryLo0 (selector 0) or EntryLo1, sign-extended |
