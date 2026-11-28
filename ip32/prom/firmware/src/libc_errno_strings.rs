//! Error numbers as text: the message table for the ARCS error codes, the one-line report a failed
//! command prints, and the system's identifier with its "SGI " prefix dropped.

#[cfg(target_arch = "mips")]
use crate::rt::Global;

/// Codes 0 to 34. A null slot (22 to 30) has no message.
// 0x81053950 to 0x81053b38, table at 0x8105fa50
const MESSAGES: [Option<&[u8]>; 35] = [
    Some(b"no error\0"),
    Some(b"argument list too long\0"),
    Some(b"permission denied\0"),
    Some(b"resource temporarily unavailable\0"),
    Some(b"bad file descriptor\0"),
    Some(b"resource busy\0"),
    Some(b"bad addresss\0"),
    Some(b"invalid argument\0"),
    Some(b"IO error\0"),
    Some(b"is a directory\0"),
    Some(b"too many open files\0"),
    Some(b"too many links\0"),
    Some(b"filename too long\0"),
    Some(b"no such device\0"),
    Some(b"no such file or directory\0"),
    Some(b"execute format error\0"),
    Some(b"not enough space\0"),
    Some(b"no space left on device\0"),
    Some(b"not a directory\0"),
    Some(b"no a tty\0"),
    Some(b"media not loaded\0"),
    Some(b"read only filesystem\0"),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(b"address not available\0"),
    Some(b"timed out\0"),
    Some(b"connection closed\0"),
    Some(b"could not connect to server\0"),
];

/// The message of `code`, if it has one.
pub fn message(code: i32) -> Option<&'static [u8]> {
    usize::try_from(code).ok().and_then(|i| MESSAGES.get(i).copied().flatten())
}

// 0x81053b54, 0x81053b68, 0x81053b70, 0x81053b80
#[cfg(target_arch = "mips")]
const UNKNOWN_ERROR: &[u8] = b"unknown error %d\0";
#[cfg(target_arch = "mips")]
const PATH_PREFIX: &[u8] = b"%s: \0";
#[cfg(target_arch = "mips")]
const TEXT_LINE: &[u8] = b"%s\n\0";
#[cfg(target_arch = "mips")]
const SGI_PREFIX: &[u8] = b"SGI \0";

/// Where the text for a code without a message is built (the stock buffer is the first of the
/// stdio scratch strings).
#[cfg(target_arch = "mips")]
#[unsafe(link_section = ".bss.late")]
static UNKNOWN_TEXT: Global<[u8; 64]> = Global::new([0; 64]);

/// The text for error `code` (0x81046550): its message, or "unknown error N" built in a static
/// buffer that the next such call overwrites.
#[cfg(target_arch = "mips")]
pub fn libc_errno_strings_fn_046550(code: i32) -> *const u8 {
    if let Some(m) = message(code) {
        return m.as_ptr();
    }
    let buf = UNKNOWN_TEXT.as_ptr().cast::<u8>();
    unsafe { crate::libc_stdio::sprintf(buf, UNKNOWN_ERROR.as_ptr(), code) };
    buf
}

/// Prints "PATH: MESSAGE" and a newline, or only the message when `path` is null (0x810465b0).
#[cfg(target_arch = "mips")]
pub fn libc_errno_strings_fn_0465b0(code: i32, path: *const u8) {
    if !path.is_null() {
        unsafe { crate::libc_stdio::printf_console(PATH_PREFIX.as_ptr(), path) };
    }
    unsafe { crate::libc_stdio::printf_console(TEXT_LINE.as_ptr(), libc_errno_strings_fn_046550(code)) };
}

/// The identifier of the configuration tree's root with a leading "SGI " removed; null when the
/// tree is empty (0x81046600). Only the first three characters are compared.
#[cfg(target_arch = "mips")]
pub fn libc_errno_strings_fn_046600() -> *const u8 {
    use crate::libc_string_mem::ram::lw;
    let root = crate::config_tree_core::GetChild(0);
    if root == 0 {
        return core::ptr::null();
    }
    let id = lw(root + crate::config_tree_core::IDENT) as usize as *const u8;
    if crate::libc_string_mem::strncmp(id, SGI_PREFIX.as_ptr(), 3) == 0 { unsafe { id.add(4) } } else { id }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What SGI's routine did under Unicorn (tests/record/monitor_stock.py): a message, or the
    /// "unknown error N" text built for a code without one.
    const STOCK: &str = include_str!("../tests/monitor_stock.txt");

    #[test]
    fn messages_match_the_stock_routine() {
        let mut seen = 0;
        for l in STOCK.lines().filter(|l| l.starts_with("errno ")) {
            let f: Vec<&str> = l.split(' ').collect();
            let code = f[1].parse::<i64>().unwrap() as u32 as i32;
            let want: String = (0..f[3].len() / 2).map(|i| u8::from_str_radix(&f[3][2 * i..2 * i + 2], 16).unwrap() as char).collect();
            let got = message(code).map_or(format!("unknown error {code}"), |m| String::from_utf8_lossy(&m[..m.len() - 1]).into_owned());
            assert_eq!(got, want, "{l}");
            seen += 1;
        }
        assert!(seen > 40);
    }
}
