# O2 PROM `firmware` segment (4.18): error numbers as text

Covers the module `libc-errno-strings` of the segment loaded at `0x81000000`: three routines at
`0x81046550`, `0x810465b0` and `0x81046600`, the message table they read, and the errno text an
ARCS error code maps to. Addresses are run-time addresses of the segment unless a data address is named.
Written from the shipped 4.18 segment (sha256 `9cfc303d...`) and from runs of the first routine under
Unicorn. 4.8 was not compared.

Grades: **established** = read in the instructions and reproduced by running them; **observed** = a
recorded Unicorn run of the stock routine; **inferred** = what the map's role text or the strings
suggest, with no recorded run behind it; **unknown** = not settled.

## Routine 1: code to text (`0x81046550`)

Takes one 32-bit signed code and returns a pointer to a NUL-terminated text.

- Codes 0 to 21, 31 to 34 return the message in the table below, observed for each.
- Codes 22 to 30 have no message and return the unknown-code text, observed for each.
- Any other code, negative or 35 and above, returns the unknown-code text, observed for `-3`..`-1`,
  `35`..`41`, `0x7fffffff` and `0x80000000` (printed as `-2147483648`).
- The unknown-code text is `unknown error N`, with `N` in signed decimal. It is built in a static
  buffer, so the next call that builds one overwrites it. Callers must copy it before the next call.
  The buffer's address is not part of the contract.

Message table, observed (codes 0 to 34, text exactly as the stock routine returns it, typos included):

| Code | Text |
|---|---|
| 0 | no error |
| 1 | argument list too long |
| 2 | permission denied |
| 3 | resource temporarily unavailable |
| 4 | bad file descriptor |
| 5 | resource busy |
| 6 | bad addresss |
| 7 | invalid argument |
| 8 | IO error |
| 9 | is a directory |
| 10 | too many open files |
| 11 | too many links |
| 12 | filename too long |
| 13 | no such device |
| 14 | no such file or directory |
| 15 | execute format error |
| 16 | not enough space |
| 17 | no space left on device |
| 18 | not a directory |
| 19 | no a tty |
| 20 | media not loaded |
| 21 | read only filesystem |
| 31 | address not available |
| 32 | timed out |
| 33 | connection closed |
| 34 | could not connect to server |

`bad addresss` (three s) is what the stock table holds; the Rust keeps it so the text stays the same.

## Routine 2: print a failure (`0x810465b0`)

Takes a code and a path pointer. When the path is not null it prints the path, then `: `, through the
console printf. Then it prints the text of the code (routine 1) and a newline.

Inferred from the map's role text (`%s: ` in the routine's strings). Not recorded under Unicorn. The
exact separator and the trailing newline are unverified until a run records them.

## Routine 3: the system name (`0x81046600`)

Returns a pointer to the identifier of the first child of the configuration tree's root, with a leading
`SGI ` dropped, or null when the tree has no child.

Inferred from the map's role text (`SGI ` in the strings). Not recorded under Unicorn. Open: whether
the comparison is three characters, as the Rust does, and what it returns for an identifier of exactly
`SGI`.

## What is not settled

- Routines 2 and 3 have no recorded stock run. The Rust versions are unproven against the stock
  routines until the recorder replays them. The recorder needs the 4.18 segment, which is not in the
  repository.
- Callers: the command monitor's failure report and the start-up path call these routines. Their
  calling conventions are in the monitor and boot modules, which are not on this branch.
