//! The `os_type` variable of the ship build (docs/designs/os-type.md): `irix` or `nt`. The O2's byte order comes from the CPU
//! module's mode PROM, which no firmware can write, so the early check only says when the stored choice and the running half differ.

#![allow(unused_unsafe)]
#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

pub const NAME: &[u8] = b"os_type\0";
pub const DEFAULT: &[u8] = b"irix\0";

const MSG_WANT_NT: &[u8] = b"os_type is \"nt\" and this machine started in IRIX mode.\n\
The PROM cannot change the byte order: set the CPU module for Windows NT (little-endian) and power the machine off and on.\n\0";
const MSG_WANT_IRIX: &[u8] = b"os_type is \"irix\" and this machine started in Windows NT mode.\n\
The PROM cannot change the byte order: set the CPU module for IRIX (big-endian) and power the machine off and on.\n\0";
pub const MSG_REFUSED: &[u8] = b"os_type must be \"irix\" or \"nt\".\n\0";

/// The two values `setenv` accepts, matched without regard to case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Irix,
    Nt,
}

/// The mode a value names, or None for any other text.
pub fn parse(value: &[u8]) -> Option<Mode> {
    let end = value.iter().position(|&c| c == 0).unwrap_or(value.len());
    let v = &value[..end];
    if v.eq_ignore_ascii_case(b"irix") {
        Some(Mode::Irix)
    } else if v.eq_ignore_ascii_case(b"nt") {
        Some(Mode::Nt)
    } else {
        None
    }
}

/// The mode a stored value asks for: anything but `nt` reads as irix.
pub fn wanted(value: &[u8]) -> Mode {
    parse(value).unwrap_or(Mode::Irix)
}

/// The notice for a stored choice that disagrees with the half that is running, none when they agree.
pub fn notice(value: &[u8], running_little_endian: bool) -> Option<&'static [u8]> {
    match (wanted(value), running_little_endian) {
        (Mode::Nt, false) => Some(MSG_WANT_NT),
        (Mode::Irix, true) => Some(MSG_WANT_IRIX),
        _ => None,
    }
}

/// Once per start, before autoboot and the menu: prints the notice when `os_type` and the running byte order differ.
#[cfg(target_arch = "mips")]
pub fn early_check() {
    let value = crate::env_core::getenv(NAME.as_ptr());
    let text: &[u8] = if value.is_null() { b"" } else { unsafe { core::ffi::CStr::from_ptr(value.cast()) }.to_bytes() };
    if let Some(msg) = notice(text, cfg!(target_endian = "little")) {
        unsafe { crate::libc_stdio::printf_console(msg.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_irix_and_nt_parse_and_case_does_not_matter() {
        assert_eq!(parse(b"irix"), Some(Mode::Irix));
        assert_eq!(parse(b"NT\0"), Some(Mode::Nt));
        assert_eq!(parse(b"Nt"), Some(Mode::Nt));
        for bad in [&b""[..], b"nt4", b"windows", b"irix ", b"1"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_stored_byte_that_is_neither_reads_as_irix() {
        assert_eq!(wanted(b"nt"), Mode::Nt);
        assert_eq!(wanted(b"garbage"), Mode::Irix);
        assert_eq!(wanted(b""), Mode::Irix);
    }

    #[test]
    fn the_notice_appears_only_when_the_choice_and_the_running_half_differ() {
        assert!(notice(b"nt", false).unwrap().starts_with(b"os_type is \"nt\" and this machine started in IRIX mode."));
        assert!(notice(b"irix", true).unwrap().starts_with(b"os_type is \"irix\" and this machine started in Windows NT mode."));
        assert_eq!(notice(b"nt", true), None);
        assert_eq!(notice(b"irix", false), None);
        assert_eq!(notice(b"garbage", false), None);
        assert!(notice(b"garbage", true).is_some());
    }
}
