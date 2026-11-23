# O2 PROM `firmware` segment (4.18): the ARCS interface, the configuration tree and the path resolver

Reviewed against the shipped segment; the reviewed pages are in the chips repository, platforms/ip32/prom-firmware-*.md (commit 41f1dda3).

Trace and emulator results are model behaviour, not hardware.

What six groups of the firmware segment do, in our words: the ARCS I/O entries and the table of open files
(arcs-io), path names and the choice of component and driver (arcs-path-resolve), the restart block
(arcs-restart-block), the five halt-vector stubs (arcs-entry-stubs), the configuration tree and its walker
(config-tree-core) and the IP32 board's own part of the tree (config-ip32). Written from the shipped 4.18
segment at its run-time addresses (load `0x81000000`), from request traces of it on QEMU's `o2` (R10000
offering, console=d, AutoLoad=No) and from running the stock routines under an emulator on generated inputs.
Grades: **established** = read in the instructions and reproduced in the emulator run; **observed** = seen in
the trace or emulator only; **inferred** = what a value means. SGI's names (ARCS entry names, `IP32k.c`,
assert text) are used where a string or the vector gives one; the other names are the module map's. 4.8 was
not read.

Module ranges: arcs-io `0x8100e900`-`0x8100f640` (the I/O entries), `0x81016e3c`-`0x81017220` (the file
table, the idle poll, the control entry) and `0x8103a7f0`-`0x8103a868`; arcs-path-resolve `0x8100f640`-
`0x810101e0`; arcs-restart-block `0x8103a964`-`0x8103aa38` and `0x81047db0`-`0x81048000`; arcs-entry-stubs
`0x81000578`-`0x81000654`; config-tree-core `0x8100be70`-`0x8100c494` and `0x810469bc`-`0x81046bd8`;
config-ip32 `0x81002c80`-`0x81002d08` and `0x81003524`-`0x81003ce4` (`0x8100354c`-`0x81003660` is the one-wire
CRC and belongs to ds2502-onewire).

## What the stock boot does with them

First-run record numbers in the stock trace give the order (**observed**): `select_console` names `serial(0)`
(1392290); `build_config_tree` (1811075) runs the installers; `build_restart_block` (2486300); `clear_file_table`
(2486495); the start-all-drivers walk (2486519); `init_filesystem_drivers` (2488427) and the registration of the
filesystem names after it (2488435); `open_console` (2489031), which closes and opens descriptors 0 and 1 and so
runs `Close` (2489041), `Open` (2489178) with the path resolver (2489232 to 2489287); `init_system_id` (2490120) and
`GetTime` (2490250); then the idle poll, `Write` and the control entry from the console wait loops (2981369 and
later).

**The tree build runs eight installers**, in the order of the table at `0x81054280` (all tagged for the root):
CPU, FPU, caches and memory (`0x81003a54`); the CRM display (`0x8102f8d0`); the MACE Ethernet (`0x81009248`);
the serial controllers (`0x8100a18c`); audio (`0x81000934`); the PS/2 keyboard (`0x8101fe70`); the SCSI chip's
early set-up (`0x81019170`); and PCI (`0x81011f28`). Three more records carry tag 0 and are never run. First-run
record numbers in the trace: 1811194, 1811577, 1811727, 1829567, 1830641, 1830652, 1831562, 1831672.
**Hardware requests the walk makes** (request scan over records 1811075 to 2490000, grouped by calling routine):
the CPU installer reads the eight CRIME bank words (the memory size) and nothing else; the display installer
reads CRIME `+0x004` and the transfer-engine register at `0x15000400`; the Ethernet installer writes and reads
the MAC (`0x1f28xxxx`), runs the PHY management cycles and about 3400 CRIME-timer delays and reads the Ethernet
address from the one-wire chip (ISA word `0x1f310008`, thousands of read-write pairs); the serial installer
programs both UARTs (`0x1f390xxx` and `0x1f398xxx`, bytes); audio and the keyboard use the MACE audio and PS/2
windows (`0x1f320xxx`, doublewords) with many CRIME timer polls between them; PCI sets the bridge and probes
configuration space (`0x1f080cf8` and `cfc`); the SCSI early set-up resets the Adaptec chip and writes its
registers (`0x1a001xxx`, bytes). Only the first and the serial installer are rebuilt in this slice; the others
are later modules, so a rebuilt segment lacks those requests unless they are added.

## The configuration tree (config-tree-core)

**Node** (established), 0x38 bytes of big-endian words, from the firmware heap: `+0x00` class, `+0x04` type,
`+0x08` flags, `+0x0c` version (16 bits) and `+0x0e` revision (16 bits), `+0x10` key, `+0x14` affinity mask,
`+0x18` size of the configuration data, `+0x1c` identifier length, `+0x20` identifier address, then SGI's own:
`+0x24` parent, `+0x28` next sibling, `+0x2c` first child, `+0x30` driver entry (see the file entry below),
`+0x34` private copy of the configuration data. The first 0x24 bytes are the ARCS COMPONENT a caller passes in.
Nodes are named by their address; 0 means none. **Variables**: the root (`0x81060a70`), and the queue of late
installers (head `0x81060a60`, tail `0x81060a64`, the node being run `0x81060a68`, the previous batch's tail
`0x81060a6c`).

**GetPeer, GetParent, GetChild** return `+0x28`, `+0x24`, `+0x2c`; GetChild of 0 returns the root.
**GetConfigurationData(buffer, node)** copies `+0x18` bytes from the node's private data when both the size and
the data pointer are non-zero and returns 0, else 7. **SetKey** (module map name `set_component_key`) stores its
second argument in `+0x30`; the name is a misnomer: the word is the driver entry (the serial installer passes
`0x81009a18`), which the open path and the start-all-drivers walk read.

**AddChild(parent, component, data)** (`0x8100c030`), in order: if the parameter block's version halfword
(`0xa0001008`) is non-zero, a component version that differs prints `WARNING: AddChild %s(%d) different from
system %s(%d).` with `"version"`, the component's value, `"version"` and the block's value; the same for the
revision halfword (`+0x0a`) with `"revision"`. malloc 0x38; none: return 0. Copy 0x24 bytes from the component.
Identifier length non-zero: malloc length+1, copy length+1 bytes (padded) from the component's identifier
address; failing, free what was made and return 0. **Data**: size (now in the node) and the caller's data
pointer both non-zero: malloc size, copy size bytes, then for each of the words at offsets 4, 8, 12 and 16
that is non-zero make a private string copy (`strdup`) and store its address in the copy; any failure frees
the identifier, the four strings (including ones still holding the caller's pointers: **established** quirk)
the data and the node and returns 0. Otherwise the node's data word is 0. Finally the sibling, child and driver
words are zeroed, the parent word set, and the node appended as the last child of the parent (the first child
when there is none); a parent of 0 links nowhere (the root is made this way). Returns the node.

**DeleteComponent(node)**: 7 for 0 or a node with children. A node with no parent just makes its peer the root
(and is not freed). Otherwise it is unlinked from its parent's chain and freed, with its identifier and, when it
has data, the four strings and the data. Returns 0. Stock frees the identifier even when it is a constant string
(the CPU and FPU nodes' identifiers are, see below): a harmless free of a non-heap address in that allocator
(**observed** in the emulator run only, never run in the boot).

**SaveConfiguration** (`0x8100c3a0`) calls the CPU save-configuration hook, which prints `CRASH calling
cpu_savecfg` and spins; not run.

**The install records** (`0x81054280`, 12 bytes, ended by a zero routine): routine, tag, one unused word. Tag 1
means "under the root"; any other tag is the address of the record whose nodes the routine is for.
**walk_install_records(tag, parent)** (`0x8100c3c0`): for each record in order whose tag matches, call its routine
with `parent`; then the nodes it added are those after the last node already handled (the first child when none
was), and for each such node the walk recurses with the record's address as tag, then goes on. The walker's
"already handled" cursor is kept across records, so a later record's new nodes are only the ones it adds.
**build_config_tree** (`0x8100be70`): clear the queue's tail and head, build the root and store it as the tree's
root, walk with tag 1, then drain the queue: take head and tail, clear head and tail, record them as "current" and
"previous tail", and for each queued node call its routine with its component, store the next node as current
**before** freeing the node, and repeat from the head while routines queued more.
**register_install_node(component, routine)** (`0x8100bf30`) mallocs 12 bytes (`cannont malloc space for
RegisterInstall node`, sic, through `panic` on failure), fills {component, 0, routine} and appends it (stock stores
the tail before the head when the queue is empty).

**Searches** (the module map's names are loose): `find_component_by_type(node, type)` is a depth-first search that
tests a node's type word, then its children, then its peers, and returns the first match or 0 (used for the console
and the boot device). `find_component_by_key` actually counts the nodes of the given **type** below and after a node.
`find_component_by_class(node)` walks children and peers and, for each node of class 5 (controller) with type 0x10
or 0x11, appends each of its children to a 16-word result table (count at `0x81072fb8`, table `0x81072f78`);
stock does not check the table's end and would write over the count, the Rust drops the extras.

## The IP32 board's tree (config-ip32)

All templates are 36-byte components with version 1 revision 10; the builders ask AddChild for a copy and patch
the copy. **Root** (`0x810039fc`): class 0 type 0, identifier `SGI-IP32` (length 9, so AddChild mallocs 9 and
copies 9); a failure asserts `root`, `IP32k.c`, line 1003 and returns 0. **The installer** (`0x81003a54`), under
the parent it is given: CPU (class 1 type 1, affinity 1, identifier length 11 for `MIPS-R4000`; the identifier
word is then replaced by the string for the PRId family; key 0); under the CPU: FPU (class 1 type 2, affinity 1,
length 14, identifier word replaced the same way), primary instruction cache (class 2 type 3), primary data
cache (the same template with the type set to 4), the secondary cache when there is one (type 7), a third cache
when there is a tertiary (type 7 for the tertiary and 8 for the secondary), and **the memory (class 3 type 9,
also a child of the CPU, not of the root)**. Each failed AddChild asserts with the node's name, `IP32k.c` and
lines 1026, 1031, 1036, 1040, 1058 or 1071 (secondary, no tertiary), 1063 and 1078 and carries on with a null
node, which stores through address 0 (the Rust stops there).

**PRId table** (family = PRId bits 15:8 after the R5000 part-number fold; the lookups use the whole value shifted
right by 8): 4 `MIPS-R4400`, 9 `MIPS-R10000`, 0x0e `MIPS-R12000`, 0x20 `MIPS-R4600`, 0x21 `MIPS-R4700`, 0x23
`MIPS-R5000`, 0x27 ` QED-RM7000` (with a leading space, as the string has it), anything else `MIPS-?????`; the FPU
strings append `FPC`. The identifier word points at the constant, not at a copy. **Memory key**: the memory size in
bytes shifted right by 12 (4 KB pages). **Cache key**: top byte 1; the next byte log2 of the line size; the low
16 bits log2 of the size in pages; "log2" is `log2_ceil`, 0 for a value below 2, else the smallest n with
1<<n >= the value (a value above 0x40000000 never ends, **observed**). The line and size come from the CPU set-up's
words: primary I, primary D, secondary (`0x81060038`; a copy at `+0x3c` is only tested for non-zero), tertiary
(`0x81060040` and line at `+0x50`), by node type (3, 4, 7 with tertiary 0, 7 with tertiary, 8). Any other type
asserts `0`, `IP32k.c`, line 986. **Console names**: four accessors return `video()`, `serial(0)`, `keyboard()`,
`pointer()`; the stock boot reads only the second. `console_char_out_raw` sends one character to the serial
polled transmit; `config_malloc_failed(name)` prints `Cannot malloc %s component of config tree.` then
`Incomplete config tree -- cannot continue.` (neither run).

## The restart block (arcs-restart-block)

**cpu_key_of_tree** (`0x8103a964`): the key of the first child of the root that is class 1 type 1, found once and
remembered (flag `0x81072118`, key `0x8107211c`); all ones when the root is missing, is not class 0, or has no such
child (nothing is remembered then). **Block** (0x228 bytes, established): `+0` signature word `0x42545352` (bytes
`BTSR`; the map says RSTB), `+4` length, `+8` version 1 and `+10` revision 10 (halfwords), `+12` next block, `+0x18`
processor id (the key), `+0x1c` boot status, `+0x20` checksum, `+0x24` save-area length 0x200. **build_restart_block**
(`0x81047e80`): look the key up in the chain at the parameter block's `+0x0c`; none: **alloc_restart_block** mallocs
0x228, links it at the head and returns it (0 when out of memory: nothing then happens). Then keep the block's next
word, clear the 0x228 bytes, store signature, length, version, revision, next, save-area length, processor id and
the checksum (SGI's checksum routine returns 0). `set_restart_flags(mask)` ors the mask into the **first** block's
boot status (the menu loop passes 0x40) and rewrites the checksum word; `restart_block_helper_c` clears bits the same
way; `helper_a` finds the first processor's block, `helper_b` compares its checksum word with the routine's answer.

## The halt-vector stubs (arcs-entry-stubs)

`0x810005a4`, `0x810005d0`, `0x810005fc`, `0x81000628` and `0x81000578` are the first values of ARCS vector entries 3
(Halt), 4 (PowerDown), 5 (Restart), 6 (Reboot) and 7 (EnterInteractiveMode). Each reads the parameter block's
firmware-vector pointer (`+0x20`) and calls the routine in that vector at `+0x0c`, `+0x10`, `+0x14`, `+0x18` and
`+0x1c`. After the start-up code patches the vector those entries hold the flash routines, so the stubs are the
way a program (and `panic_notice`) reaches them; before the patch they would call themselves. Not run in the boot.

## Path names (arcs-path-resolve)

**Grammar** (established): `name(n,n,n)name(n)...rest`: a keyword, an open bracket, up to three decimal or
0x-hex numbers separated by commas (each optional), a close bracket; several such tokens; then anything. A path is
first rewritten if it starts with one of three **aliases** (`0x81055834`): `dksc(a,b,c)` is `scsi(a)disk(b)part(c)`,
`tpsc(a,b,c)` is `scsi(a)tape(b)part(c)`, `bootp(a)` is `network(a)tftp()`; the key list may carry fewer keys than
the alias (they are zero); the new text goes in a buffer of format length + remainder length + 10 per key + 1
bytes that the caller frees. `parse_one_component` (`0x8100f848`) splits `name(n)`: the first `(` and the first `)`
after it must bound one number (`strtoul`), else it reports no token and leaves the text as the rest.

**Finding the component** (`find_component_for_path`, `0x8100f9c0`, recursive over the tree): with type 0x29
("the whole path") the next token is parsed and each row of the device table (30 rows at `0x8105fb00`: keyword,
the fewest characters the token must have, node type) whose keyword begins the token and for which the token is
long enough is tried by searching the node's children for that type and the token's number as key, with the text
after the token. The first hit is returned. When no row matched, the unconsumed text is saved (`0x81060c00`) and the
node itself is the answer (0 when the type was 0x29); when rows matched but none found its node the search goes on
through the children and then the peers. A search for a given type compares type and key before parsing again.
The table in order: scsi 12, disk 15, rdisk 27, serial 19, video 21, keyboard 34, pointer 33, network 20, network
37, multi 14, tape 16, tape 29, line 36, monitor 31, eisa 10, cdrom 17, disk 17, worm 18, par 22, pointer 23, key
24, audio 25, fdisk 28, modem 30, printer 32, dti 13, pci 38, term 35, other 26, other 40.

**resolve_path_and_driver(path, entry)** (`0x8100fba8`). A path that starts with the keyword `mem` or `null` (the
two keywords of `0x81055810`) is given to that keyword's routine, which makes its own component (not rebuilt; not
run); a positive answer is an error. Otherwise the path goes through the alias rewrite and the component search
from the root (none: 13). A node with no driver word: if it is a controller (class 5) the first child that has a
driver or is not a controller takes its place (13 when none). **Entry fields**: `E_KEY` is the node's key; when the
node's parent's parent is a SCSI adapter (type 12) the unit is that adapter's key and the key is the parent's,
otherwise the unit is the parent's key; the partition is 0. The text left over is parsed again: a token of at
least 4 characters that begins `partition` sets the partition number and the next token is read; `bootp` becomes
`tftp`; `console(0)` or `console(1)` sets the console-in or console-out bit of the entry mode (another number: 7)
and `name` is consumed; any other token naming a registered device name (below) with key 0 sets the filesystem
driver (key not 0: 7). Whatever text remains (after the consumed token, or the unrecognised token and all after
it) becomes the file name: a private copy in `E_FS_PATH`. Finally `E_COMPONENT` and `E_DRIVER` are set.
**GetComponent(path)** is the alias rewrite and the search, freeing the rewritten path.

**Registered device names** (the filesystems): private vector 5 `register_device_name(routine, name, type_mask)`
mallocs a 32-byte node {routine, mask, 16-byte name, next}; 16 is out of memory, 12 a name over 16 characters;
the node goes on the head of the list (`0x81060c10`). Vector 6 removes a name (7 if absent).
`init_filesystem_drivers` empties the list and calls each filesystem's registration routine (disk volume header,
network file transfer, tape volume; not rebuilt yet). `path_match_name(name, length)` finds a name with an exact
length match. `path_name_helper(entry)` is used when an open has a file name but no filesystem: it clears the
entry's filesystem driver and operation word, takes the bits for the node's type (types 15, 17, 18 and 27: 0x8b;
16 and 29: 0x24; 20 and 37: 0x50; 28: 0x21; other types: 7) and asks each registered filesystem whose mask shares
a bit to probe the entry (call with the address of `E_FS_OP`, which is 0); the first to answer 0 becomes the entry's
filesystem driver (7 when none).

## The I/O entries and the table of open files (arcs-io)

**File entry** (100 bytes of words, from the heap, cleared): `+0x00` operation, `+0x04` key, `+0x08` partition,
`+0x0c` buffer, `+0x10` count, `+0x14`/`+0x18` position (high, low words), `+0x1c` block number, `+0x20` error,
`+0x24` unit, `+0x2c` mode flags, `+0x30` driver entry, `+0x34` node, `+0x38` the operation word handed to a
filesystem driver, `+0x3c`/`+0x40`/`+0x44`/`+0x48` copies of node, driver, the entry and the file name (made after a
successful open), `+0x58` filesystem driver, `+0x5c` file name, `+0x60` the table slot. **The table** has 20 words
(`0x81061790`); `alloc_file_entry` takes the first empty slot, mallocs 100 and clears it (a failed malloc leaves the
slot empty and returns 0; a full table returns 0 without allocating), `free_file_entry` frees the name, empties the
slot and frees the entry; a descriptor is the slot number (`get_file_entry` gives 0 for 20 and above).

**Driver protocol** (established; this is not a table of routines): the device's driver is one routine called as
`driver(node, entry)` with the operation in `+0x00`: 0 init, 1 open, 2 close, 3 read, 4 write, 5 directory entry,
6 read status, 7 poll, 10 mount, 0x10 ioctl, 0x11 file information; it returns 0 or non-zero and puts the error
code, when there is one, in `+0x20`. A filesystem driver is `fs(&entry+0x38)` with the operation in that word: 0
probe, 1 open, 2 close, 3 read, 4 write, 5 directory entry, 6 read status, 7 file information; it uses `+0x0c`,
`+0x10`, `+0x20` of the same entry. The serial driver's dispatcher is the one at `0x81009a18`.

**Mode bits**: 1 read, 2 write, 4 do not wait (ioctl 0x6601), 8 the wait loops poll this driver, 0x20 block
device, 0x40 output device, 0x80 terminal, 0x100 create, 0x200 supersede, 0x400 directory, 0x800 and 0x1000 the path
named `console(0)` and `console(1)`. **Error codes** used: 2 access denied, 4 bad descriptor, 7 invalid, 8 I/O error
(the default when a driver fails without saying why), 9 is a directory, 10 too many files, 12 name too long, 13 no
such device, 16 out of memory, 18 not a directory, 20 no such device or address.

**Open(path, mode, &fd)** (`0x8100e900`): `*fd` = -1; a null path: 7; no free slot or memory: 10; the path resolver's
errors; a path with a console keyword whose node lacks the console flags (0x18): 7; a node without a driver or
with the Failed flag: 13. The mode (0 to 8; else 7) needs the node's input flag (0x20) or output flag (0x40) or
both and adds 0x001 (read), 0x002 (write), 0x003, 0x102, 0x103, 0x202, 0x203, 0x401 (open directory) or 0x502
(create directory); a refused mode: 2. A file name is required for any of the 0x700 bits (18). The node's type adds
mode bits (types 15 to 18 and 27 to 29: 0x60, 20 and 37: 0x40, 33: 0x80). The driver is called with operation 1; a
failure returns the entry's error (8 if none) and frees the entry without a close. Then the copies are stored; with
no filesystem driver but a file name the node must be an output device (7) and `path_name_helper` is asked (20 if no
filesystem takes it); a filesystem driver without a file name: 7. The filesystem driver is probed (operation 0) when
the path named it, then opened (operation 1); a failure there closes the driver (operation 2), frees the entry and
returns the filesystem's code (or `+0x20`). Success: position 0, `*fd` = slot, 0.
**Read(fd, buf, count, &n)**: bad descriptor or no read bit: 4; a directory: 9; the idle poll runs; with a filesystem
driver it reads through that (n = the filesystem's count). Without: nothing for count 0; a non-block device is one
driver call with the whole count, advancing the position by the count it reports; a block device gets whole 512-byte
blocks straight into the buffer when the position is block-aligned and at least a block remains, and otherwise a
one-block read into a stack buffer and a copy of the wanted part; failing, `*n` = 0 and the entry's error (8). Success
reports the requested count. **Write(fd, buf, count, &n)** is the mirror with no bounce buffer: a block device
with an unaligned position prints `offset not on block boundry` and fails with 8. **Close**: a bad descriptor or an
entry with no mode: 4; closes the filesystem driver and the driver (operations 2), frees the entry, reports 8 or the
entry's error if either failed. **Seek(fd, &pos, mode)**: mode 0 sets, 1 adds (64-bit), else 7; a negative result is
ignored; `*pos` gets the position. **GetReadStatus** asks (operation 6, or the filesystem's 6) and returns the error
word when it fails (the serial driver's 3 for no input). **GetDirectoryEntry** needs a directory opened with a
filesystem driver. **Mount(path, arg)** resolves the path in a temporary entry and calls the driver with operation 10
and `arg` in the count word. **GetFileInformation** sets the count to 0x44 and asks (operation 0x11, or the
filesystem's 7). **SetFileInformation** only runs the idle poll and returns 7. **GetEnvironmentVariable** and
**SetEnvironmentVariable** call the environment (mode 0). **GetTime** fills the time structure (`0x81060be0`) from
the RTC and returns its address. **init_system_id** (`0x8100f324`) stores `SGI` and a zero byte at the system id
(`0x81060bf0`), zeroes eight bytes after it, and when `eaddr` is set stores its characters 6, 7, 9, 10, 12, 13, 15 and
16 **one after the other at the same byte** (the first byte of the second half), so that byte ends as the last digit
(established: eight stores to one address); **GetSystemId** returns the structure.

**device_ioctl(fd, request, arg)** (private vector 0): -1 for a descriptor that is not open. 0x6601 sets or clears
the no-wait bit; 0x7409 stores whether the node's type is 0x15 (display) at `*arg` (**the module map's "is it a
terminal" is not borne out; `console_query_ioctl` therefore answers "is it the display"**); 0x740c stores whether
the node is a terminal (types serial 0x13, line 0x24, display 0x15, keyboard 0x22, pointer 0x21); 0x740a stores `arg`
at one variable (`0x81061788`) and returns the old value; 0x740b stores whether `arg` is 0 at another
(`0x81061824`) and returns the old value; any other request goes to the driver with operation 0x10, the request in
`+0x0c` and `arg` in `+0x10`. **idle_poll**: counts the call (`0x810617fc`), runs the timeout check on every 16th,
the power-request poll every time, gives each open file that has the poll bit operation 7, then runs every pending
signal handler. **close_stale_descriptors** closes every descriptor that is not a terminal (all 20 slots).
**alloc_io_buffers** mallocs 1 KiB for DMA (`out of io buffers` through `panic` when none) and returns it;
**free_io_buffer** passes its argument to the DMA free.

## Run in the stock boot, and not

Run: `Open`, `Write`, `Close`, `GetTime`, `init_system_id`, `clear_file_table`, `device_ioctl`, `idle_poll`, the
file-table helpers, `console_query_ioctl`, `close_stale_descriptors`; the path routines `decode_adapter_prefix`,
`parse_one_component`, `match_filesystem_keyword`, `find_component_for_path`, `resolve_path_and_driver`,
`init_filesystem_drivers`, `register_device_name`; `build_config_tree`, `set_component_key`, `GetPeer`, `GetChild`,
`AddChild`, the walker, `find_component_by_type`; the restart-block builder and helpers; the CPU, FPU, cache, memory
and root builders and `console_name_serial0`. Not run (translated from the instructions, covered by the emulator
replays): `Read`, `Seek`, `GetReadStatus`, `GetDirectoryEntry`, `Mount`, the information and environment entries,
`GetSystemId`, the file-name, comment and error paths, the unregistration, DeleteComponent, GetParent,
GetConfigurationData, SaveConfiguration, the three other searches, the stubs, the other console names.

## What the Rust does differently

The installer table has the CPU/cache/memory and the serial installers only; the filesystem registration table is
empty; the `mem` and `null` keywords stop the machine; a null node after a failed assertion ends the CPU installer
instead of storing through address 0; the class search drops results past 16; the cache key of an unknown cache
type is stored as 0 (stock's is stack garbage); after a failed identifier allocation in AddChild the node's data word is taken as empty (stock reads an unset word); `console_query_ioctl` of a closed descriptor answers 0 (stock: stack garbage); the
system id's partial-word stores are one word store; the file table, the tree variables, the system id and the
time structure are Rust statics, not at SGI's addresses. The ARCS entries take u32 addresses internally and
pointers at the ABI; the driver is called as `driver(node, entry)` with both as 32-bit addresses.

## Verification

Four replay fixtures (`tests/arcs_tree_stock.txt`, `arcs_path_stock.txt`, `arcs_restart_stock.txt`,
`arcs_io_stock.txt`) were recorded by running the stock routines of this range under an emulator with the library
calls (malloc and free with a bump heap, printf, getenv, the clock, signals) replaced by logging stand-ins and the
string, memory and number routines running as shipped: every call's return value, the calls it made (allocation
sizes and results, frees, printed text) and each changed word of heap, parameter block and buffer memory are the
expected values, and the Rust runs the same sequence against a model of the same memory. They cover 8 PRId
families and cache layouts, random AddChild, DeleteComponent and searches with allocation failures and version
mismatches, the walker with nested and queued installers, 40 path spellings and aliases, registered filesystems,
open in every mode against nodes with each flag combination, driver and filesystem failures, reads and writes at
block-aligned and unaligned positions, control requests, the idle poll with signals and the halt stubs. 16 hand
mutations of the Rust were each caught except two that change nothing observable (an equal comparison, and the
order of two stores to different words of an entry that is only looked at afterwards). Not checked: the order of
RAM stores within one routine (the fixtures compare the final words), and the later modules' installers.

## What would settle the open points

The roles of the three tag-0 install records and of the third word of each record; the private vector entries that
are not in these modules; what the ioctl variables at `0x81061788` and `0x81061824` are read by (no reader was
looked for; the rebuilt code exports them).
