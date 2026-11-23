//! Console output for the loader's own messages and for ARC Write.
use core::fmt;

use crate::board;

pub fn put(b: u8) {
    board::put(b)
}

/// ARC consoles take 8-bit CSI (0x9b); a serial terminal wants ESC [.
pub fn put_arc(b: u8) {
    if b == 0x9b {
        put(0x1b);
        put(b'[');
    } else {
        put(b);
    }
}

pub struct Out;
impl fmt::Write for Out {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                put(b'\r');
            }
            put(b);
        }
        Ok(())
    }
}

#[macro_export]
macro_rules! p {
    ($($a:tt)*) => {{
        use core::fmt::Write as _;
        let _ = write!($crate::console::Out, $($a)*);
    }};
}
