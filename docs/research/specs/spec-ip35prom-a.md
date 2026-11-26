# IP35 CPU PROM 6.210, work package a: the microsecond timer

Written from the shipped 6.210 payload (segment sha256 `55492438...`, the PROM at `0x1fc00000`) and the first-slice stock trace
([notebook](../../notebooks/prom.md)). Grades: established (the instructions were read), observed (the stock run did it on the model), inferred.
Addresses are segment offsets, which are flash offsets. The chips page
[prom-l1-request-timeouts](https://forge.example/owner/chips) (`platforms/ip35`) reached the same unit from the code; this page is the
routines' own behaviour. "Node window" is the xkphys uncached I/O window of the node's own registers, `0x9200000000000000` plus the register offset.

The counter is the real-time counter at node offset `+0x1030100`. The divider register at `+0x1604200` sets its rate; every conversion
between microseconds and counter ticks uses `ticks = ((divider & 0x3ff0) >> 3) + 2` per 200 microseconds.

| Address | Behaviour | Grade |
|---|---|---|
| 0x6b600 | no arguments. Stores `1 << 32` to the divider, 0 to the counter, then loads the doublewords at flash `+0x78` and `+0x80` (the configuration record's bus clock, +0x18, and the counter's clock, +0x20, through the uncached flash window `0x9000000018000060`), divides the first by the second, and stores `(((quotient >> 1) - 1) << 4) \| (1 << 32) \| 1` to the divider. Stops with a divide-by-zero break when the second is zero | established; observed (one run per boot start) |
| 0x6b68c | no arguments. Reads the divider and writes it back with bit 0 cleared | established |
| 0x6b6b4 | no arguments. Reads the divider and writes it back with bit 0 set | established |
| 0x6b6d8 | `(us)`: reads the divider, then stores `us * 200 / ticks` (product modulo 2^64, an unsigned division) to the counter | established |
| 0x6b73c | no arguments. Reads the divider, then the counter, returns `counter * ticks / 200` (product modulo 2^64) | established; observed (it is the wait loops' time source, millions of calls per boot) |
| 0x6b79c | `(us)`: computes `deadline = counter + us * 200 / ticks` (reading the divider first, then the counter once) and reads the counter again until it is not below the deadline. SGI's loop divides the counter's address by one twice a pass, which is kept | established |

The rebuild ([ip35/prom/src/pk_a.rs](../../../ip35/prom/src/pk_a.rs)) writes the first five in Rust, with the same device requests in the same order, and keeps the last
as SGI's instructions: its length sets how often the counter is read, so the pass count of a wait follows it. The Rust versions are shorter than
SGI's (the compiler needs no delay-slot nops and folds the address building), so a wait that calls 0x6b73c runs a different number of passes; the comparison
treats the counter as a time register (SPEC.md, Polls). Unverified: the break on a zero clock (SGI's code stops, the rebuild's division is allowed to be
undefined there); whether other registers than the two named change the divider's field.

The differential harness (`tools/ip27prom-diff/scenarios_ip35.py`, 60 scenarios: eight clock pairs for 0x6b600, twelve divider values for each of the others, four waits) runs SGI's bytes and the rebuild's on
the same scripted registers.
