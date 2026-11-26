# Indy and Indigo2 PROM (IP24 5.3 Rev B10), work package a: leaf routines and wrappers of the first slice

Written from the shipped IP24 5.3 Rev B10 image (sha256 `333a0b2e...`, 524,288 bytes, the PROM at `0xbfc00000`) and the first-slice stock trace on iris
([notebook](../../notebooks/prom.md)). Grades: established (the instructions were read), observed (the stock run did it on iris), inferred. Addresses are
flash offsets (image offset = address minus `0xbfc00000`; the PROM also runs from `0x9fc00000`). The code is 32-bit (o32 frames: `sw ra,20(sp)` under a 24-byte
frame). The reset path, where this PROM first differs from the others, is on the chips pages
[reset-byte-order](https://forge.example/owner/chips) and [prom-software](https://forge.example/owner/chips) (`platforms/ip22`); this page is the routines' own behaviour.

| Address | Behaviour | Grade |
|---|---|---|
| 0x0bcf8 | returns 0 | established |
| 0x48b20 | returns at once | established |
| 0x0bdec, 0x0bdf8 | return `0x9fc4ca78` and `0x9fc4ca80`: addresses of two constants in the PROM's own data (`lui 0x9fc5` plus a negative `addiu`) | established |
| 0x3e230 | returns its own return address | established |
| 0x3e238 | returns the stack pointer as the call arrived | established |
| 0x34a40 | returns coprocessor 0 register 9 (Count) | established |
| 0x34a64 | returns register 16 (Config), one `nop` after the read | established |
| 0x3e294 | returns register 15 (PRId), one `nop` after the read | established |
| 0x3e250 | `(new)`: reads register 12 (Status), writes `new` to it, returns the old value; a `nop` after each | established |
| 0x0eaa0 | `(new)`: the same, with the write in the return's delay slot and no `nop` | established |
| 0x0eaac | `(addr, value)`: stores `value` at `addr` with the top three bits set to `101` (the uncached segment) | established |
| 0x0ea90 | no arguments. Reads the memory controller's CPUCTRL0 (`0xbfa00004`) and drops the value; callers use it to make a preceding write land | established |
| 0x0afcc | returns bits 4:1 of the word at `0xbfbd9858` (peripheral bus, board strapping) | established |
| 0x0afe4 | returns bit 0 of the same word | established |
| 0x0355c | `(n)`: adds `n` to the word at `0xa8740008` and returns the old value | established |
| 0x441d0 | `(s)`: length of the NUL-terminated string at `s` | established |
| 0x4419c | `(dst, src)`: copies the string and its NUL, returns `dst` | established |
| 0x44770 | `(c)`: a table in the PROM's data at `0x9fc7eef0` has two bytes per character code: if bit 0 of the byte at `+1` is set, returns the byte at `+0x102`, else `c` | established |
| 0x433f0 | `(p)`: stores `p + 0x80` at `p + 0x300`, 0 at `p + 0x304`, 0 at `p` (a list head), in that order | established |
| 0x019d4 | `(bank)`: the memory controller keeps two banks to a register (`0xbfa000c4` for banks 0 and 1, `0xbfa000cc` for 2 and 3, the register pair read as signed compare `bank < 2`); returns the high half for an even bank and the low half for an odd one | established |
| 0x028c4, 0x028e4, 0x02924, 0x02944, 0x029e4, 0x3a0a0, 0x3e3e0 | wrappers: save `ra` in a 24-byte frame, make one call (`0x1111c`, `0x110b0`, `0x11684`, `0x116e8`, `0x115f0`, `0x0eaa0` with `0x4001`, `0x33f70` with a third argument of 1), restore and return the callee's result | established |

Observed in the first slice (reset to `Running power-on diagnostics...`): 26 of these 28 routines run; `0x028e4` and `0x0eaac` are not reached (the executed list is
`windy/prom/executed.d/s1.txt`, the functions `functions.txt`). What the values mean beyond the routine (why Status is swapped, what `0xbfbd9858` straps) is not read here.

The rebuild ([windy/prom/src/pk_a.rs](../../../windy/prom/src/pk_a.rs)) writes 12 of the 28 in Rust and 16 as SGI's own instructions where a frame, a hazard slot or a delay slot is the
behaviour: the coprocessor-0 accessors, the memory-controller read, the seven wrappers' frames and the bank register selection (Rust's selection is nine words longer than the function). 17 of
the 28 are byte-identical to SGI's. The Rust ones make the same requests in the same order and are shorter than SGI's function (the overlay clears the rest of the range to zero words);
their register use differs (a Rust leaf does not use `at`). The differential harness (`tools/ip27prom-diff/scenarios_ip24.py`, 137 scenarios) compares SGI's bytes and the rebuild's on scripted
registers; 82 of them are of functions whose bytes equal SGI's, so they show only that the scenario reaches its path. It found two address misreadings (a register base and the high half of a constant) before any capture.
