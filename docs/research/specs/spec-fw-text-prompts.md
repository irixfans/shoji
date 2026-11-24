# O2 PROM `firmware` segment (4.18): prompted text input helpers and the tab pane (module text-prompts)

Not yet independently reviewed.

Emulator results are model behaviour, not hardware.

What the seventeen routines at `0x81042870` to `0x810472cc` do, in our words. The module map calls the group "prompted
text input"; it holds two kinds of thing: small console helpers (a key wait with a timeout, a line reader, a dotted
address parser and printer, a word counter) and the routines of a tab pane widget of the graphical menu's toolkit.
Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`, addresses are run-time
addresses) and from running the stock routines under an instruction-level emulator (Unicorn, MIPS IV) with the
firmware around them replaced by scripted stand-ins. Grades: **established** = read in the instructions and
reproduced by running the stock routine, compared with the Rust; **inferred** = what a name or value means; **not
run** = read in the instructions, nothing reached it.

Rebuilt in `windo2/prom/firmware/src/text_prompts.rs` (the helpers), `text_prompts_panes.rs` (the pane) and
`text_prompts_target.rs` (their glue to the rest of the firmware); offsets and constants are in
`text_prompts_regs.rs`. The host tests replay `tests/text_prompts_stock.txt` (parser, host part, word counter, tab
drawer; recorder `tests/record/text_prompts.py`) and `tests/text_prompts_calls_stock.txt` (the rest; recorder
`tests/record/text_prompts_calls.py`).

## Who calls what (established, by call sites)

- The pane routines `new_pane`, `add_tab`, `select_tab`, `current_tab` and `clear_tabs` are called from the menu
  action routines between `0x81012bd8` and `0x810145cc` (the install-source dialogs). The two handlers are reached
  only through the window records.
- `parse_dotted_address` is called from `0x810133f8` and from `0x8102a09c` to `0x8102a258`; `address_text` from
  `0x81026c40` and from `0x8102a3f8` to `0x8102b838`; `host_part` from `0x81021274`, `0x81026c68` and `0x81026ca0`
  (the network set-up routines are inferred from the strings they use). `count_words` is called from the menu actions
  and from `0x810468a0`, next to the call of `read_line` at `0x81046888`.
- `wait_for_key` is called from `0x81014ed8`, inside the boot loader's file loader, and from `0x81045b9c`.
- None of this runs in the stock boot to the first menu prompt (the module map marks every routine not run).

## Statics

- A jump buffer of 13 words (`0x81072d40`) that the key wait fills and its interrupt handler returns to.
- A buffer of 32 bytes (`0x81072d80`) that the address printer builds its answer in. The Rust keeps 16, the longest
  text with its end.
- A word (`0x81072dd4`): the address the resume thunk jumps to. The console mode switch (`0x81043560`, not rebuilt
  yet) stores it and puts the thunk's address in its own jump buffer.
- The line reader returns to the menu loop's jump buffer (`0x810720e0`), which the menu loop owns.

## The helpers

**Key wait, `0x81042870` (established; 17 scripted runs).** Takes a timeout in seconds, a set of "yes" characters and
a set of "no" characters (either may be a null pointer or empty). It reads the clock, installs its handler for signal
2 (remembering the old one), saves its registers in the jump buffer, and then polls console descriptor 0: when the
read status says input is waiting it reads one byte, and if the read succeeds and the byte (never a zero byte) is in
the yes set the answer is 1, else in the no set 0. The yes set is checked first. A failed read, or no input, loops.
With a non-zero timeout it also checks the clock before the first poll and after each one, and answers 2 once the
clock is not below start plus timeout (unsigned, so a deadline that wraps ends the wait at once). A timeout of zero
waits for ever. Whatever the answer, it puts the old signal handler back. The handler (`0x81042a0c`) returns to the
saved registers with value 1, which makes the wait answer 0. The recording holds the order of calls (clock, install,
save, status, read, ..., restore), the answers and the interrupted run. The host tests replay the polling; the
install, save and restore around it are checked against the recording by reading only.

**Line reader, `0x81047090` (established; 17 scripted inputs).** Reads characters from the console into a 128-byte
buffer, echoing each, until the line is complete: 127 characters stored, or a return (13) or newline (10), which
echoes a newline, ends the line with a zero and returns. Backspace (8) and delete (127) take back the last character
(echoing backspace, space, backspace) and do nothing on an empty line. `^U` (21) takes back every character the same
way and leaves the line empty. `^D` (4) and escape (27) leave for the menu through its jump buffer. Every other value,
including the other control characters, 28 and above, and -1 from a failed read, is stored as its low byte and echoed
as the full value. The routine first turns the text cursor on, and returns 0. The jump table at `0x81053cd0` has 24
entries for the values 4 to 27; it names the four behaviours above and sends the rest to the store path. A full line
is closed with a zero at index 127.

**Address printer, `0x81042cf0` (established; 10 values).** Formats a 32-bit word as four decimal numbers, most
significant byte first, separated by dots (the stock routine runs the string formatter on the four bytes with
`%d.%d.%d.%d`), into the static buffer, and returns it. Each call overwrites the last answer.

**Address parser, host-part picker and word counter** (`0x81042a84`, `0x81042a40`, `0x810471f8`; established;
replayed against 25, 10 and 8 inputs). The parser accepts up to four parts, each decimal, octal after a `0` (the
digits 8 and 9 are accepted) or hexadecimal after `0x`, answers `0xffffffff` for text it does not accept, and puts
the last part in the low bytes when fewer than four are given. The host part is the low 24, 16 or 8 bits by the
address's class. The word counter counts runs of non-white-space and copies the first run out.

## The tab pane

Window records are the toolkit's (see `spec-fw-gui-toolkit.md`): list links, then the parent (`+0x08`), a kind
halfword (`+0x0c`), a flags halfword (`+0x0e`), the rectangle (`+0x10` left, `+0x14` bottom, `+0x18` right, `+0x1c`
top), the pointer state (`+0x20`) and the handler (`+0x24`).

- A **pane** is 0x38 bytes: kind 5, flags 0, the current tab (`+0x28`), the address of its tab array (`+0x2c`), the
  capacity (`+0x30`) and the count (`+0x34`).
- A **tab** is 0x34 bytes in that array: kind 0, flags 0x0c, state 0, the pane (`+0x28`), a heap copy of the label
  (`+0x2c`) and a spare word (`+0x30`, set to 0).

**`new_pane`, `0x81042e14` (established; the first run and four other shapes).** Takes the left edge, the bottom
edge, the width and the height. Allocates the record through the toolkit's allocator (which prints a message and
answers 0 when the heap is full; the routine does not look) and fills it as above, with the right and top edges one
less than edge plus size, the capacity the height divided by 28 (signed, truncating), and count and current zero. It
allocates 52 bytes a tab for the array (also for a capacity of 0 or less) and puts the pane at the head of the window
list.

**`add_tab`, `0x81042ed0` (established).** Takes a pane, a label and a flag. Answers 0 when the count has reached the
capacity. Otherwise the new tab is the next element of the array: its label is a heap copy (length plus one) of the
text, the count goes up, and the pane's current tab becomes it when it is the first or the flag is non-zero. The tab's
left edge is the pane's, its right edge 24 more, its bottom edge the pane's top edge less 28 times the new count and
its top edge 24 above that. It gets the tab handler and the pane, and is put at the head of the window list. Answers
the tab.

**`clear_tabs`, `0x81042fe0` (established).** For every tab in order: frees its label, then takes the tab down through
the toolkit (`0x8103cd04`, which unlinks it, calls its handler with "free" and repaints what it covered). Sets the
count and the current tab to 0 and redraws the pane, which then holds no tabs (so only the grey fill of a pane with a
parent is drawn).

**`select_tab`, `0x81043064`, and `current_tab`, `0x810430a4` (established).** `select_tab` takes a pane and an index
and answers 0 when the index is not below the count. The comparison is signed, so a negative index gets through and
points before the array. Otherwise it makes that tab current without drawing and answers the tab that was current.
`current_tab` answers the current tab.

**`draw_pane`, `0x810430ac` (established).** A pane with a parent is first painted grey (`0x8103c7a8`). Then for each
tab in order: draw the tab, set colour 0, move to six right of the tab's right edge and eight up from its bottom edge,
and draw the label in text style 3 with a limit of the pane's right edge less the tab's right edge less 6.

**`draw_tab`, `0x81043184` (established).** Reads the pane, state, flags and position from the tab record, draws the
body in the selected or the plain colour and, unless bit 1 of the flags is set, the four corner pieces picked by the
state, and, when the pane's current tab is this one, the marker. Replayed against 64 combinations, and inside the
pane's own draw and click recordings.

**Handlers (established).** The pane's (`0x81042d40`): event 1 draws the pane; event 2 clears the tabs, then frees the
tab array and the pane. The tab's (`0x81042da0`): event 1 draws the tab; event 4 (a click) does nothing when the tab is
already current, otherwise makes it current, redraws the tab that was current (when there was one) and then this one.
Every other event does nothing.

## The two stubs at the end

`0x810472b0` is a plain return. `0x810472c0` loads the word at `0x81072dd4` and jumps to it: it is the resume address
the console mode switch stores in a jump buffer, so a `longjmp` to that buffer continues at the stored address (not
run; read from the instructions and from the store in the mode switch).

## What was run, and what was only read

`tests/record/text_prompts_calls.py` runs each stock routine under Unicorn with the clock, console, signal and
jump-buffer routines, the toolkit's allocator and window-list calls, and the display's colour, move and blit
operations replaced by stand-ins that log their arguments and answer from scripts: 17 key waits, 10 addresses, 17
lines, and 41 pane steps (creation, five adds into a four-tab pane, selection in and out of range, drawing, both
handlers, clearing and freeing, and four other pane shapes). The tab drawing, the toolkit's blit and the string
routines run as they are in the segment. The Rust replays each step on a model of the same stand-ins and compares the
answer, the calls made and the bytes changed. All agree; the steps that draw need the user's segment for the bitmaps
and skip without it.

Read only, not run: the order of the key wait's signal and jump-buffer calls in the Rust build (read in the built
instructions), the jump to the menu from the line reader, the resume thunk, and the glue to the real toolkit. The
stock routines do not run in the stock boot, so no capture covers them.

Differences kept on purpose: the Rust line reader returns after the jump to the menu (stock never gets there); the
address printer does not call the stock formatter; the clock, console and toolkit are traits so the host tests can
run the routines.
