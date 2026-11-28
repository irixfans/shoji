# IP27 CPU PROM 6.156, work package ar: the module NIC, router and console passes of slice 6 (flash 0x4966c, 0x49a20, 0x49bc4, 0x4a008, 0x4a308, 0x4a5e0, 0x4a82c, 0x4a90c, 0x4aa70, 0x4abb8, 0x4add4)

Written from the shipped 6.156 payload (sha256 of the container `0dbd5d5f...`) and the slice 6 stock request trace, as for [package al](spec-ip27prom-al.md), whose grades it uses. Each routine is SGI's instruction sequence in assembly, laid at SGI's address, so the rebuilt bytes equal SGI's and callers, frames and delay slots are SGI's. Rust was tried only for 0x4afd0: it came out 32 bytes over its 536-byte range, and the flash has no hole that size (472 bytes at most). The others were not tried in Rust.

| Address | Behaviour | Grade |
|---|---|---|
| 0x4966c | Prints a progress line and each module's board descriptions (0x3a7dc). Callees 0x04010, 0x3a7dc, 0x3a9d8, 0x3ab30, 0x41e5c, 0x46dc0, 0x474a8, 0x57844 and 0x5ac1c. | inferred |
| 0x49a20 | Reads a meta router's manufacturing NIC and prints it ("M ROUTER MFG NIC") or the vector read error. Callees 0x3ac48, 0x3ae4c, 0x3c248, 0x40510, 0x4cf50, 0x54e20 and 0x569cc. | inferred |
| 0x49bc4 | "Reading module NIC": the midplane board's NIC, serial and module ID, with the barrier-sync and missing-component warnings. Eighteen callees including 0x3a9d8, 0x3aaf0, 0x3ab30, 0x3ac20, 0x41df4, 0x41e5c and 0x45884. | inferred |
| 0x4a008 | Reads each router's manufacturing NIC and prints it ("ROUTER MFG NIC") or the vector read error. Callees 0x3ac48, 0x3ba14, 0x40510, 0x4cf50, 0x54e20, 0x569cc and 0x5ac1c. | inferred |
| 0x4a308 | Runs the link walk 0x3b844 and the router passes 0x3ba14, 0x3bb24, 0x3bb8c and 0x3c248. Callees only; it prints nothing. | inferred |
| 0x4a5e0 | Adds meta and HUBless routers ("Adding meta router NIC", "Adding HUBless rtr NIC") and warns when one cannot be added to a node. Callees 0x3c248, 0x3c2c8, 0x3c430, 0x50320, 0x569cc, 0x57844 and 0x5ac1c. | inferred |
| 0x4a82c | For each hub with bit 28 of its flags clear, reads two bytes of its state with 0x55fd8 and, when both are zero, sets bit 31 of its flags. One pass over the table. | inferred |
| 0x4a90c | Runs the backplane frequency check 0x3a3a4 and the unit setters 0x3a5ac and 0x3a60c. Callees only; it prints nothing. | inferred |
| 0x4aa70 | Compares a name with "SN0" and "SN00" and prints "ERROR: %S: is NOT %s" on a mismatch. One print through 0x57844. | inferred |
| 0x4abb8 | Sets up a meta router for an intra-partition reset (0x3c9b4 three times, 0x3cbac, 0x3cd44) and prints "meta_rtr_setup: Unable to setup META-RTR NIC" on a failure. Uses the route lookup 0x46b84. | inferred |
| 0x4add4 | The ForceConsole check and the console change: "New console on module %d", "Setting ConsolePath variable and resetting". Callees 0x3c740, 0x4793c, 0x548fc, 0x55104, 0x57844, 0x5ac1c and 0x5ad88. | inferred |

Paths read in the disassembly: 0x4a82c.
Outline only (the callees, strings and the shape of the loops were read, not every path): 0x4966c, 0x49a20, 0x49bc4, 0x4a008, 0x4a308, 0x4a5e0, 0x4a90c, 0x4aa70, 0x4abb8, 0x4add4. Their descriptions say what the callees and messages show, not more.
The stock run executes every one (executed.d/s6.txt) with no RAM stores in its slice 6 trace. The harness (`scenarios_ar.py`, seeded random inputs chosen so that both runs finish) compares both builds; with equal bytes it can only show that the rebuild keeps SGI's code at SGI's addresses and that the scenarios reach the routine. Not run against stock: any path the stock slice 6 does not take.
