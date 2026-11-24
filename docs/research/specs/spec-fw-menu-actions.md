# O2 PROM `firmware` segment (4.18): the menu items and the install-source dialogs

Reviewed against the shipped segment only; no chips-repository page covers these routines.

Trace and emulator results are model behaviour, not hardware.

Written from the shipped 4.18 `firmware` segment (flat image loaded at `0x81000000`), from stock runs of it on QEMU's `o2`
(R10000 offering, console=d, AutoLoad=No) and from stock routines run under Unicorn. Addresses are run-time addresses.
Grades: **established** = read in the instructions and reproduced by running the stock routine under an emulator against
recorded inputs, or seen in a stock run on the model; **software expectation** = read in the instructions, never executed
by any run made; **observed** = seen in a run only. 4.8's `firmware` segment was not checked.

Rebuilt in `windo2/prom/firmware/src/{menu_actions,menu_actions_choices,menu_actions_regs}.rs`. The replay is three of the
`menu_actions_choices` tests (the failure texts, the device descriptions and the text dialog's first screen) over
`tests/menu_actions_stock.txt`, recorded by `tests/record/menu_actions.py`; running the recorder again on the stock segment
reproduces that file byte for byte. The console runs quoted below are kept in
[`docs/notebooks/prom/menu-actions/`](../../notebooks/prom/menu-actions/), stock and rebuilt side by side.

## What the module is

The range `0x81012528` to `0x8101482c` holds twenty routines: the handlers of the System Maintenance Menu's items (the menu
runner in `menu_loop` calls them through the item table), the dialogs that ask where the installation tools are, and the
helpers those use. The stock boot to the first `Option? ` never runs any of it, so the stock boot trace covers none of the
module; every grade below comes from the two kinds of run named above. Items 2 to 5 sit behind the PROM password check and
item 6 shows only on the graphical menu (`menu_loop`).

| Stock range | Routine | Job |
|---|---|---|
| `0x81012528` | `start_system_item` | Item 1. |
| `0x810125a8` | `install_item` | Item 2. |
| `0x81012678`, `0x8101269c` | `diagnostics_item`, `run_diagnostics` | Item 3. |
| `0x81012988` | `monitor_item` | Item 5. |
| `0x810129f4` | `recover_item` | Item 4. |
| `0x81012ac4` | `keyboard_item` | Item 6, graphical menu only. |
| `0x81012ec0` | `report_load_failure` | Say why a tools load failed. |
| `0x81012ff8` | `show_message_and_wait` | Show a message and wait for the user. |
| `0x810130c4` | `describe_device` | One-line text for an install device. |
| `0x81013304` | `ask_remote_source` | Ask for the address, host and file of a remote source. |
| `0x81013628` | `ask_for_media` | "Insert the installation CD-ROM now." |
| `0x810136c4`, `0x810136d4` | `dialog_button`, `install_dialog` | The graphical install dialog. |
| `0x81013ed8`, `0x81013f00` | `text_dialog_interrupt`, `text_dialog` | The text install dialog. |
| `0x81014588`, `0x81014638` | `collect_devices`, `add_to_drive_list` | Find the devices of a source. |
| `0x8101466c` | `load_and_run_tools` | Load a program and run it with arguments. |
| `0x810147e8` | `print_escape_hint` | "Press <Esc> to return to the menu." |

Routine names are the module map's or descriptive; none comes from the segment.

## The menu items

**Start System** (item 1). Clears the screen (on a graphical menu with `verbose` unset it switches the console's menu mode
instead), calls the boot module's `start_system` and, if that returns non-zero, shows "Autoboot failed" through
the wait-for-menu routine. Returns 0. Not run; `start_system` is a later stage.

**Install System Software** (2) and **Recover System** (4). On a graphical menu each opens the graphical install dialog
(titles "Install System Software" with button "Install", and "System Recovery" with "Accept"); a non-zero answer (the user
cancelled) ends the item. On the text console each clears the screen, centres its title line ("Installing System
Software..." or "System Recovery..."), prints the escape hint and runs the text dialog, which fills a 256-byte buffer with the
device to load from. Install then sets the interrupt signal back to default and calls `load_and_run_tools` with the
program name `installation tools`, the option `OSLoadOptions=mini` and no third argument; Recover passes `recovery tools`,
`OSLoadOptions=mini` and `initstate=3`. Either hands the loader's answer to `report_load_failure` (named
"Installation" or "Recovery") and returns 0. Text path: established up to the dialog and back (see below); the load itself is
not run.

**Run Diagnostics** (3). Clears the option word, then: signal 2 to default, break characters `^C` and Esc set on the
console (ioctl `0x740a`), screen cleared, "Starting diagnostic program..." centred, the escape hint. If the tree has a
CD-ROM drive it names the drive's path, says "Checking for Distribution CD-ROM on <path>.", tries to open `<path>part(8)sashARCS`
and, if that opens, prints "Booting IDE from Distribution CD-ROM." and loads `<path>part(8)sashARCS` with the program
`<path>part(7)/stand/ide.` plus an extra suffix from the error-text module, else prints "Distribution CD-ROM not found.
Booting installed IDE." With no CD-ROM, or after that message, it takes `SystemPartition` from the environment: unset or
empty gives "No SystemPartition set", no `)` in it gives "SystemPartition is not set correctly" (both through
`show_message_and_wait`, then return 0). Otherwise it appends `ide` after the last `)` (or, when `diskless` starts with `1`, `stand/ide` after the last `/` that follows
the first `:`, if there is one) and loads that; when the load fails and the system is not diskless it
retries once with `SystemPartition` plus `sash` and the program `stand/ide`. The last step is always the failure report
(named "Diagnostics", source number set to 4). Established for the "No SystemPartition set" path including the return to the
menu (stock and ours print the same bytes, below); the rest is a software expectation.

**Enter Command Monitor** (5). Switches the console to interactive mode, clears the screen and prints `Command Monitor.  Type
"exit" %sto return to the menu.` where the argument is `or click on "done" ` when the console is a display and empty
otherwise; returns 1, which makes the menu runner hand over to the monitor. Established through the banner.

**Select Keyboard Layout** (6, graphical only). A window with a four-column list of the layouts BE, DE, de_CH, DK, ES, FI, FR,
fr_CH, GB, IT, JP, NO, PT, SE, US and Custom, selected from the `keybd` variable (US when unset; Custom when the name matches
none), and Apply and Cancel buttons. Typing a letter goes through the list box's letter lookup. Enter applies, Esc cancels.
Apply stores the chosen name in `keybd` (not for Custom) and re-reads the layout; both end the item with 0. Software
expectation; no run opens the graphical menu's dialogs.

## Install sources

Four sources, numbered 1 to 4 on the dialogs: remote tape, remote directory, local CD-ROM, local tape. Each needs a tree node
of one type (network adapter `0x14` for both remote ones, CD-ROM `0x11`, tape `0x10`), the remote ones ask for the server
first, and all but the remote directory ask for the media. The module keeps the chosen source in a word at `0x81060ccc` and
the number of devices of its kind in `0x81060cb0`.

**Device description** (`describe_device`; established, 162 Unicorn runs). A node of type `0x11` or `0x10` reads "Local
[SCSI ]CD-ROM drive N" or "Local [SCSI ]Tape drive N" (SCSI when the parent's type is `0xc`), N the node's key, followed by
" on controller M" when the parent's key M is not 0. A node of type `0x14` reads, for source 0, "Remote tape [FILE] on server
HOST" with the brackets left out when FILE is `/dev/tape`, and, for other sources, "Remote directory FILE from server HOST";
both end with a full stop, and when the tree has two or more devices of the kind "on network N" follows the host with no
space between them (a quirk the replay confirms). An unset variable prints as `<NULL>`. Any other node type leaves the
buffer as it was. Stock reads the parent's fields only for the two drive types; so does the Rust.

**Failure messages** (`report_load_failure`; established, 128 Unicorn runs). By the loader's answer: 14 gives "TOOL tools not
found at HOST:FILE" for the remote sources and "TOOL tools not found" for the local ones (a newline ends both); 20 gives
"Unable to reach server HOST" for the remote ones only; 31 to 33 give "Network error while loading TOOL tools"; everything else,
including 20 for the local sources, gives "Cannot load NAME -- REASON." plus newline, REASON the error module's text for the
answer (looked up only then). HOST and FILE are `netinsthost` and `netinstfile`. The result goes to
`show_message_and_wait`.

**The wait** (`show_message_and_wait`). Unless the tape device was typed in, `tapedevice` is first set to the empty string.
On a display console it shows the message in a one-button dialog (Continue); otherwise it shows the cursor, prints the
message, switches the console to interactive mode, prints "Unable to continue; press <enter> to return to the menu: ",
reads a line and re-enters the interactive entry. The text path is established through a stock and an ours run (below).

## The text dialog

`text_dialog` stores the console's break characters (`^C`, Esc) and the interrupt signal handler, and sets its own; the
handler jumps back to a `setjmp` made at entry, so `^C` and Esc end the dialog with the answer 3, which every caller treats as
"give up". It then shows the four sources, each as `N) Remote Tape` (or `X)` when the tree has no device of that type; the
selected one in brackets), the devices of the selected source as `a)`, `b)` ... with `*` on the current one, and the prompt
"Enter 1-4 to select source type, [a-X to select the source, ]<esc> to quit, or <enter> to start: ". A line is read; an empty
line means Enter. The first key is preselected: with `tapedevice` set none, else the CD-ROM if the tree has one, else the local
tape (established, 32 Unicorn runs; the same table gives which sources show `X)`). A digit `1`..`4` picks that source (or says
"Remote Tape not available." and so on), asking the server for a remote one and then listing its devices; a letter picks that
device (a letter past the last says "device 'c' not available"); Enter with a device picked collects `device-path`, asks for the media where the source needs it, stores the path in
`tapedevice` and appends `sashARCS` (for a CD-ROM) or `(sashARCS)`, `/sa` before it for a remote directory. Enter with
nothing picked says "no source selected."; any other key says "invalid input: 'c'". A set `tapedevice` is the first device,
`a`.

Observed on the model (console=d, AutoLoad=No, R10000 offering, no CD-ROM, tape or Ethernet node in ours): the idle screen,
"no source selected." on Enter, the return to the menu on Esc and on ^C, all through Install and through Recover, print the
same bytes in the stock firmware and in ours, except that stock lists the two remote sources as available because its tree
has an Ethernet node and ours does not yet (the Ethernet installer is a later stage). Run Diagnostics prints the same bytes
through "No SystemPartition set" and the return to the menu on Enter (the stock return runs the power-on diagnostics again,
which takes longer than a short wait). Item 5 prints the same banner; stock then shows the monitor's prompt and ours stops
in the monitor, which is a later stage. The runs used a local build whose password check returns "passed" (that module is
not rebuilt); the transcripts of the scenarios are the files in the notebook directory (Install with Esc, with Enter then Esc
and with ^C; Recover with Esc and with ^C; Run Diagnostics with Enter; the monitor item).

Observed, graphical menu (console=g, same build, key `2` sent through QMP): the stock firmware's Install System Software
dialog is a window titled "Install System Software" with four picture buttons labelled Remote Tape, Remote Directory, Local
CD-ROM and Local Tape (the two local ones in the flatter grey, as its tree has no such drive), a list area and Cancel and
Install buttons (Install greyed), and Esc returns to the idle menu (screendumps equal to the first). Ours clears the menu and
stops at the list box, which belongs to the text-prompt module: its screen is the bare background
([stock](../../notebooks/prom/menu-actions/graphical-install-stock.png),
[ours](../../notebooks/prom/menu-actions/graphical-install-rebuilt-stopped.png)). The same module parses a typed line, so ours
also stops at the first non-empty answer in the text dialog; only the empty line, Esc and ^C get through. The idle graphical
menu itself is unchanged by this module: its screendump equals stock's byte for byte.

## Remote source prompts

`ask_remote_source(parent, source)`: with `parent` zero it prompts on the text console, else in the dialog's fields. It
clears `netinstfile` when the source differs from the last remote one asked. It asks for the IP address until `netaddr` holds
something other than `192.0.2.1` (parsed through the text-prompt module; a failed parse keeps the old value), then the host (a
`host:file` answer sets both), then the tape device (default `/dev/tape` for a tape) or directory. The dialog form returns 0 when
the user cancels any field. Software expectation.

## Loading the tools

`load_and_run_tools(path, what, first, second)` builds an argument table in the 1136-byte string table (the path, then the
two options when not null; a failure prints "No memory for argument N (...)" and returns 16) and, on a display console with
`what` set, shows "Obtaining WHAT from HOST:FILE" for the remote sources or "Obtaining WHAT" in a dialog. It then calls the
loader with the path, the argument count and the environment, and returns its answer. Software expectation.

## The graphical dialog

`install_dialog(buffer, title, button)` builds a window sized from the screen, four picture buttons (one per source; a button
is disabled when the tree has no device of its type, and the CD-ROM, else the tape, starts selected), a list box for the
devices, and the given button and Cancel. Keys: Enter starts, `1`..`4` pick a source, letters jump in the list, Esc cancels.
Choosing a remote source asks for the server first; the start button follows the list's state. The result
is the same device path and suffix as the text dialog's. Software expectation; the module is written from the instructions and
its toolkit calls are not checked against a run.

## Differences kept and made

- Stock formats the failure and device texts into 256-byte buffers without a bound. The Rust builds them in a buffer that
  stops filling when full.
- One stock word holds both the ioctl `0x740a` value and the console's interrupt-character list. The first Rust rebuild kept
  two; the console ioctl now swaps the list's address, as stock's does. Without it Esc did nothing in the dialogs.
- Not run on the model and so unchecked against any stock run: the remote-source prompts, media prompts, device listings,
  the load and its failure reports, Start System, the graphical dialog's window and the keyboard dialog. They stop in modules
  that are still stubs (text prompts for the list box and the typed line, boot, device select, the loader, hardware
  inventory); those are later stages.
