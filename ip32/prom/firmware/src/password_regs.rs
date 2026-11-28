//! Window words and sizes the password prompt reads, and the stock sizes of its buffers.

/// A dialog window's flags word and result word: bit 28 is set when a button was pressed, and the
/// result is the number of the button.
pub const DIALOG_FLAGS: u32 = 0x4c;
pub const DIALOG_RESULT: u32 = 0x50;
pub const DIALOG_PRESSED: u32 = 0x1000_0000;
/// The result a pressed button leaves for the first button, which `read_password` treats as a
/// request to discard the typed text.
pub const RESULT_FIRST_BUTTON: u32 = 1;
