//! Decoding of the errors the HAL reports (design 6): HEART's error registers for bus errors and
//! Cause IP6, and CacheErr for a cache error. Pure functions; the printing and the bug check are
//! the callers'.
use core::fmt::{self, Write};
use hal_common::image::Image;

/// HEART registers the HAL reads for a bus error: the address and miscellaneous words at `0x88` and
/// `0x90` and the memory error address at `0x98` (software expectation: Linux `heart.h`; the model
/// reads them as zero, and what a hardware read shows is unknown).
pub const BUS_ERR_ADDR: u64 = 0x88;
pub const BUS_ERR_MISC: u64 = 0x90;
pub const MEM_ERR_ADDR: u64 = 0x98;

pub struct Text {
    buf: [u8; 160],
    len: usize,
}

impl Text {
    pub fn new() -> Text {
        Text { buf: [0; 160], len: 0 }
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

/// HEART's error vectors are 51 to 63 of the pending word; `cause` is its error cause register.
pub fn describe_heart(isr: u64, cause: u64, addr: u64, misc: u64) -> Text {
    let mut t = Text::new();
    let _ = write!(
        t,
        "HAL: HEART error: pending {:#x}, cause {:#x}, bus error address {:#x}, misc {:#x}\n",
        isr >> 51 << 51, cause, addr, misc
    );
    t
}

fn write_image(t: &mut Text, i: &Image) {
    let _ = write!(t, " in image {:#x}+{:#x} (size {:#x}, stamp {:#x}, checksum {:#x})", i.base, i.offset, i.size, i.time_date_stamp, i.checksum);
}

/// The kernel-mode instruction and data address a bus error stopped at, and the PE image holding the instruction when one is found.
/// The kernel turns a declined bus error into a bug check with four zero parameters, so this is the only place they are named.
pub fn describe_bus_error_pc(pc: u32, va: u32, image: Option<&Image>) -> Text {
    let mut t = Text::new();
    let _ = write!(t, "HAL: bus error at pc {:#x}, address {:#x}", pc, va);
    if let Some(i) = image {
        write_image(&mut t, i);
    }
    let _ = write!(t, "\n");
    t
}

/// What `CacheErr` says failed: bits 31:30 select the structure (NEC's HAL reads them this way:
/// 0 primary instruction, 1 primary data, 2 secondary, 3 system interface).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheSource {
    PrimaryI,
    PrimaryD,
    Secondary,
    SystemInterface,
}

pub fn cache_source(cache_err: u32) -> CacheSource {
    match cache_err >> 30 {
        0 => CacheSource::PrimaryI,
        1 => CacheSource::PrimaryD,
        2 => CacheSource::Secondary,
        _ => CacheSource::SystemInterface,
    }
}

/// The state the cache-error vector saves before anything cached runs.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CacheErrState {
    pub error_epc: u64,
    pub cache_err: u64,
    pub err_ctl: u64,
    pub tag_lo: u64,
    pub config: u64,
    pub prid: u64,
    pub status: u64,
    pub cause: u64,
}

pub fn describe_cache(s: &CacheErrState) -> Text {
    let mut t = Text::new();
    let src = match cache_source(s.cache_err as u32) {
        CacheSource::PrimaryI => "primary instruction cache",
        CacheSource::PrimaryD => "primary data cache",
        CacheSource::Secondary => "secondary cache",
        CacheSource::SystemInterface => "system interface",
    };
    let _ = write!(
        t,
        "HAL: cache error in {}: CacheErr {:#x} ErrCtl {:#x} ErrorEPC {:#x} TagLo {:#x}\n",
        src, s.cache_err, s.err_ctl, s.error_epc, s.tag_lo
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
    fn the_heart_message_names_the_error_vectors_cause_and_address() {
        let s = text(&describe_heart(1 << 59 | 1 << 5, 0x10, 0x20f3_0688, 0x7f));
        assert_eq!(s, "HAL: HEART error: pending 0x800000000000000, cause 0x10, bus error address 0x20f30688, misc 0x7f\n");
    }

    #[test]
    fn the_bus_error_message_names_the_pc_the_address_and_the_image() {
        assert_eq!(text(&describe_bus_error_pc(0x8010_a5c4, 0xf000_0000, None)), "HAL: bus error at pc 0x8010a5c4, address 0xf0000000\n");
        let i = Image { base: 0x8023_c000, offset: 0xb4f0, size: 0x3_0000, time_date_stamp: 0x31ec_6dd8, checksum: 0x1234 };
        assert_eq!(
            text(&describe_bus_error_pc(0x8024_74f0, 0xe10a_3008, Some(&i))),
            "HAL: bus error at pc 0x802474f0, address 0xe10a3008 in image 0x8023c000+0xb4f0 (size 0x30000, stamp 0x31ec6dd8, checksum 0x1234)\n"
        );
    }

    #[test]
    fn cache_err_bits_31_30_pick_the_structure() {
        assert_eq!(cache_source(0x0000_0000), CacheSource::PrimaryI);
        assert_eq!(cache_source(0x4000_0000), CacheSource::PrimaryD);
        assert_eq!(cache_source(0x8000_0000), CacheSource::Secondary);
        assert_eq!(cache_source(0xc000_0000), CacheSource::SystemInterface);
    }

    #[test]
    fn the_cache_message_carries_the_saved_registers() {
        let s = CacheErrState { cache_err: 0x4000_0123, err_ctl: 7, error_epc: 0x8001_0000, ..Default::default() };
        let m = text(&describe_cache(&s));
        assert!(m.starts_with("HAL: cache error in primary data cache: CacheErr 0x40000123 ErrCtl 0x7 ErrorEPC 0x80010000"));
    }
}
