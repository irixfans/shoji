//! Window record offsets of the tab pane, and the stock addresses of its bitmaps and tables.

/// Window words every record has: parent, kind, flags, the rectangle, state and handler.
pub const W_PARENT: u32 = 0x08;
pub const W_KIND: u32 = 0x0c;
pub const W_FLAGS: u32 = 0x0e;
pub const W_X0: u32 = 0x10;
pub const W_Y0: u32 = 0x14;
pub const W_X1: u32 = 0x18;
pub const W_Y1: u32 = 0x1c;
pub const W_STATE: u32 = 0x20;
pub const W_HANDLER: u32 = 0x24;
/// A tab's own words: its pane, its label and an unused word.
pub const TAB_PANE: u32 = 0x28;
pub const TAB_LABEL: u32 = 0x2c;
pub const TAB_SPARE: u32 = 0x30;
pub const TAB_SIZE: u32 = 0x34;
/// A pane's own words: the current tab, the tab array, its capacity and the number of tabs.
pub const PANE_CURRENT: u32 = 0x28;
pub const PANE_TABS: u32 = 0x2c;
pub const PANE_CAPACITY: u32 = 0x30;
pub const PANE_COUNT: u32 = 0x34;
pub const PANE_SIZE: u32 = 0x38;
/// Window kind of a pane, tab flags (decorations on) and the flag that turns them off.
pub const KIND_PANE: u16 = 5;
pub const KIND_TAB: u16 = 0;
pub const TAB_FLAGS: u16 = 0x0c;
pub const TAB_PLAIN: u16 = 2;
/// A tab is this tall, and so is the slice of the pane's height each tab takes.
pub const TAB_STEP: i32 = 28;
pub const TAB_HEIGHT: i32 = 0x18;
/// The label is drawn this far in from the tab's right edge and down from its top.
pub const LABEL_DX: u32 = 6;
pub const LABEL_DY: u32 = 8;
pub const LABEL_STYLE: u32 = 3;
/// Events a window handler gets.
pub const EVENT_DRAW: u32 = 1;
pub const EVENT_FREE: u32 = 2;
pub const EVENT_CLICK: u32 = 4;

/// The tab's picture and its pieces, by stock address: the 24 by 24 body, four tables of pointers to the
/// 12 by 12 corner pieces (drawn at y offset 12 and 0, left and right), and the marker bitmaps of the
/// current tab.
pub const TAB_BODY: u32 = 0x8105_f6f0;
pub const MARK_FACE: u32 = 0x8105_f938;
pub const MARK_LIGHT: u32 = 0x8105_f948;
pub const MARK_DARK: u32 = 0x8105_f954;
pub const MARK_SHADOW: u32 = 0x8105_f960;
pub const PIECES_Y12_LEFT: u32 = 0x8105_f96c;
pub const PIECES_Y12_RIGHT: u32 = 0x8105_f980;
pub const PIECES_Y0_LEFT: u32 = 0x8105_f994;
pub const PIECES_Y0_RIGHT: u32 = 0x8105_f9ac;
/// Two tables of four pointers each to colour lists (ended by 0xff), picked by the tab's state:
/// the lists for the y offset 12 pieces, then those for the y offset 0 pieces.
pub const LISTS_Y12: u32 = 0x8105_f9e4;
pub const LISTS_Y0: u32 = 0x8105_f9f4;
pub const LIST_END: u8 = 0xff;
/// The piece bitmaps are this many pixels square, the marker ones the sizes drawn below.
pub const PIECE_SIZE: i32 = 12;
pub const BODY_SIZE: i32 = 24;
/// The tab's colours: unselected body, selected body, and the marker's.
pub const COLOUR_BODY: u32 = 0x26;
pub const COLOUR_BODY_SELECTED: u32 = 0x27;
pub const COLOUR_MARK_LIGHT: u32 = 0x20;
pub const COLOUR_MARK_FACE: u32 = 4;
pub const COLOUR_MARK_DARK: u32 = 0;
pub const COLOUR_MARK_SHADOW: u32 = 0x24;

/// Address classes: the top bit clear is class A (24 host bits), top bits 10 class B (16), else class C (8).
pub const CLASS_TOP_BIT: u32 = 1 << 31;
pub const CLASS_TOP_BITS: u32 = 3 << 30;
pub const HOST_A: u32 = (1 << 24) - 1;
pub const HOST_B: u32 = (1 << 16) - 1;
pub const HOST_C: u32 = (1 << 8) - 1;

/// What the key wait answers: no (the second set), yes (the first set) or neither before the time ran out.
pub const KEY_NO: u32 = 0;
pub const KEY_YES: u32 = 1;
pub const KEY_TIMEOUT: u32 = 2;
/// The signal the key wait catches, and the console descriptor it reads.
pub const SIGNAL_INTERRUPT: i32 = 2;
pub const CONSOLE_INPUT: u32 = 0;

/// The line reader stores at most this many characters; its buffer is one longer.
pub const LINE_MAX: usize = 127;
/// Console characters the line reader treats specially; every other character is stored.
pub const CHAR_EOT: i32 = 4;
pub const CHAR_BACKSPACE: i32 = 8;
pub const CHAR_NEWLINE: i32 = 10;
pub const CHAR_RETURN: i32 = 13;
pub const CHAR_KILL: i32 = 21;
pub const CHAR_ESCAPE: i32 = 27;
pub const CHAR_DELETE: i32 = 127;
pub const CHAR_SPACE: u32 = 32;

/// Room for the dotted-quad text: four numbers of up to three digits, three dots and the end.
pub const ADDRESS_TEXT_SIZE: usize = 16;
