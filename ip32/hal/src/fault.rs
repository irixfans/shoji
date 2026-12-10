//! What the cache-error routine reports. Pure; the vector, the printing and the bug check are in `entry`.
use crate::cpu::is_r10000_family;
use core::fmt::{self, Write};

/// A fixed buffer for one message, since nothing may allocate on the cache-error path.
pub struct Text {
    buf: [u8; 192],
    len: usize,
}

impl Text {
    pub fn new() -> Text {
        Text { buf: [0; 192], len: 0 }
    }
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        if n == s.len() { Ok(()) } else { Err(fmt::Error) }
    }
}

/// The state the cache-error vector saves before anything cached runs, in the order it stores it. `reg26` is CP0 register 26:
/// the R10000's ErrCtl, the R5000's parity register.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CacheErrState {
    pub error_epc: u64,
    pub cache_err: u64,
    pub reg26: u64,
    pub tag_lo: u64,
    pub config: u64,
    pub prid: u64,
    pub status: u64,
    pub cause: u64,
}

/// The structure an R10000-family CacheErr names in bits 31:30 (NEC's HAL reads them this way). Unknown for the R5000:
/// its CacheErr layout is not in the chips R5000 pages, so nothing is decoded for it.
pub fn cache_source(prid: u32, cache_err: u32) -> Option<&'static str> {
    if !is_r10000_family(prid) {
        return None;
    }
    Some(match cache_err >> 30 {
        0 => "primary instruction cache",
        1 => "primary data cache",
        2 => "secondary cache",
        _ => "system interface",
    })
}

pub fn describe_cache(s: &CacheErrState) -> Text {
    let mut t = Text::new();
    let src = cache_source(s.prid as u32, s.cache_err as u32).unwrap_or("structure not decoded");
    let _ = write!(
        t,
        "HAL: cache error in {}: CacheErr {:#x} Cp0r26 {:#x} ErrorEPC {:#x} TagLo {:#x} PRId {:#x}\n",
        src, s.cache_err, s.reg26, s.error_epc, s.tag_lo, s.prid
    );
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::string::String;

    fn text(t: &Text) -> String {
        String::from_utf8(t.bytes().to_vec()).unwrap()
    }

    #[test]
    fn r10000_cache_err_bits_31_30_pick_the_structure() {
        let src = |e| cache_source(0x0926, e);
        assert_eq!(src(0x0000_0000), Some("primary instruction cache"));
        assert_eq!(src(0x4000_0000), Some("primary data cache"));
        assert_eq!(src(0x8000_0000), Some("secondary cache"));
        assert_eq!(src(0xc000_0000), Some("system interface"));
        assert_eq!(cache_source(0x0e11, 0x8000_0000), Some("secondary cache"));
    }

    #[test]
    fn an_r5000_cache_error_is_not_decoded() {
        assert_eq!(cache_source(0x2321, 0x8000_0000), None);
        let s = CacheErrState { cache_err: 0x8000_0123, prid: 0x2321, ..Default::default() };
        assert!(text(&describe_cache(&s)).starts_with("HAL: cache error in structure not decoded: CacheErr 0x80000123 "));
    }

    #[test]
    fn the_message_carries_the_saved_registers() {
        let s = CacheErrState { cache_err: 0x4000_0123, reg26: 7, error_epc: 0x8001_0000, tag_lo: 0x55, prid: 0x0926, ..Default::default() };
        assert_eq!(
            text(&describe_cache(&s)),
            "HAL: cache error in primary data cache: CacheErr 0x40000123 Cp0r26 0x7 ErrorEPC 0x80010000 TagLo 0x55 PRId 0x926\n"
        );
    }
}
