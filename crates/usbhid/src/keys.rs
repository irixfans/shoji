//! HID keyboard usages (HID Usage Tables 1.12, table 12, pages 53 to 58) to scan code set 1 make
//! codes, the encoding NT's keyboard class driver takes. The table names usages, not scan codes.

/// Set 1 make code for usage 0x04 to 0x65; 0 is no key. `is_extended` lists the 0xe0 ones.
const BASE: [u8; 0x66] = {
    let mut t = [0u8; 0x66];
    let letters = [
        0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14,
        0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c,
    ];
    let mut i = 0;
    while i < 26 {
        t[4 + i] = letters[i];
        i += 1;
    }
    // 1 to 9 and 0
    i = 0;
    while i < 10 {
        t[0x1e + i] = 2 + i as u8;
        i += 1;
    }
    // enter, escape, backspace, tab, space, - = [ ] \ non-US-# ; ' ` , . /, caps lock
    let punct = [0x1c, 0x01, 0x0e, 0x0f, 0x39, 0x0c, 0x0d, 0x1a, 0x1b, 0x2b, 0x2b, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35, 0x3a];
    i = 0;
    while i < punct.len() {
        t[0x28 + i] = punct[i];
        i += 1;
    }
    // F1 to F10, F11, F12
    i = 0;
    while i < 10 {
        t[0x3a + i] = 0x3b + i as u8;
        i += 1;
    }
    t[0x44] = 0x57;
    t[0x45] = 0x58;
    t[0x46] = 0x37; // print screen (extended)
    t[0x47] = 0x46; // scroll lock
    t[0x49] = 0x52; // insert (extended) and the navigation block below
    t[0x4a] = 0x47;
    t[0x4b] = 0x49;
    t[0x4c] = 0x53;
    t[0x4d] = 0x4f;
    t[0x4e] = 0x51;
    t[0x4f] = 0x4d;
    t[0x50] = 0x4b;
    t[0x51] = 0x50;
    t[0x52] = 0x48;
    t[0x53] = 0x45; // num lock
    t[0x54] = 0x35; // keypad / (extended)
    t[0x55] = 0x37;
    t[0x56] = 0x4a;
    t[0x57] = 0x4e;
    t[0x58] = 0x1c; // keypad enter (extended)
    let pad = [0x4f, 0x50, 0x51, 0x4b, 0x4c, 0x4d, 0x47, 0x48, 0x49, 0x52, 0x53];
    i = 0;
    while i < pad.len() {
        t[0x59 + i] = pad[i];
        i += 1;
    }
    t[0x64] = 0x56; // non-US backslash
    t[0x65] = 0x5d; // application (extended)
    t
};

/// Usages whose set 1 code follows an 0xe0 prefix.
const fn is_extended(usage: u8) -> bool {
    matches!(usage, 0x46 | 0x49..=0x52 | 0x54 | 0x58 | 0x65)
}

/// The set 1 make code of a keyboard usage and whether it takes the 0xe0 prefix, or `None` for a
/// usage with no key (and for Pause, which sends a multi-byte sequence no boot report asks for).
pub fn usage_to_set1(usage: u8) -> Option<(u8, bool)> {
    match usage {
        0x04..=0x65 => {
            let c = BASE[usage as usize];
            (c != 0).then(|| (c, is_extended(usage)))
        }
        0xe0 => Some((0x1d, false)),
        0xe1 => Some((0x2a, false)),
        0xe2 => Some((0x38, false)),
        0xe3 => Some((0x5b, true)),
        0xe4 => Some((0x1d, true)),
        0xe5 => Some((0x36, false)),
        0xe6 => Some((0x38, true)),
        0xe7 => Some((0x5c, true)),
        _ => None,
    }
}
