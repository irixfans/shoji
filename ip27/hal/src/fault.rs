//! Decoding of the errors the HAL reports (design 4.2 step 3): the Hub processor-interface
//! error registers for bus errors and Cause IP6, and CacheErr for a cache error. Pure functions;
//! the printing and the bug check are the callers'.
use core::fmt::{self, Write};
use hal_common::image::Image;

/// `PI_ERR_STATUS0` (processor A at `0x430`, clearing read at `0x438`; processor B at `0x450` and
/// `0x458`): bit 63 valid, 62 overrun, 61:25 failing physical address bits 39:3, 24:17 message command, 5:3
/// request number, 2:0 error type (Hub datasheet, hub-processor-interface). The names of the
/// type codes are not established, so the number is reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PiError {
    pub overrun: bool,
    /// The failing physical address (the register holds bits 39:3).
    pub address: u64,
    pub command: u8,
    pub request: u8,
    pub kind: u8,
}

pub fn decode_pi_status0(v: u64) -> Option<PiError> {
    (v >> 63 != 0).then(|| PiError {
        overrun: v >> 62 & 1 != 0,
        address: ((v >> 25) & ((1 << 37) - 1)) << 3,
        command: (v >> 17) as u8,
        request: (v >> 3) as u8 & 7,
        kind: v as u8 & 7,
    })
}

pub fn pi_status0_reg(cpu: u8) -> u64 {
    if cpu == 0 { 0x430 } else { 0x450 }
}

/// Offset of the clearing alias of `PI_ERR_STATUS0`: a read clears the register.
pub fn pi_status0_clear_reg(cpu: u8) -> u64 {
    pi_status0_reg(cpu) + 8
}

pub const PI_ERR_INT_PEND: u64 = 0x400;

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

pub fn describe_pi(pending: u64, status0: u64) -> Text {
    let mut t = Text::new();
    match decode_pi_status0(status0) {
        Some(e) => {
            let _ = write!(
                t,
                "HAL: Hub error pending {:#x}: address {:#x}, command {:#x}, request {}, type {}{}\n",
                pending, e.address, e.command, e.request, e.kind, if e.overrun { ", overrun" } else { "" }
            );
        }
        None => {
            let _ = write!(t, "HAL: Hub error pending {:#x}: no error status latched\n", pending);
        }
    }
    t
}

fn write_image(t: &mut Text, i: &Image) {
    let _ = write!(t, " in image {:#x}+{:#x} (size {:#x}, stamp {:#x}, checksum {:#x})", i.base, i.offset, i.size, i.time_date_stamp, i.checksum);
}

/// The kernel-mode instruction a bus error stopped at, and the PE image holding it when one is found.
pub fn describe_bus_error_pc(pc: u32, image: Option<&Image>) -> Text {
    let mut t = Text::new();
    let _ = write!(t, "HAL: bus error at pc {:#x}", pc);
    if let Some(i) = image {
        write_image(&mut t, i);
    }
    let _ = write!(t, "\n");
    t
}

/// A word of the trap frame that points into another image: the faulting routine's callers leave
/// their return addresses there (the frame's layout is not in the DDK, so the HAL scans it).
/// Trace builds only: its text must stay out of ship images.
#[cfg(any(test, feature = "trace"))]
pub fn describe_frame_word(offset: usize, value: u32, image: &Image) -> Text {
    let mut t = Text::new();
    let _ = write!(t, "HAL: trap frame +{:#x} = {:#x}", offset, value);
    write_image(&mut t, image);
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
    fn a_status_with_the_valid_bit_decodes_every_field() {
        let v = 1u64 << 63 | 1 << 62 | 0x1234_5678u64 << 25 | 0xa5 << 17 | 5 << 3 | 3;
        let e = decode_pi_status0(v).unwrap();
        assert_eq!(e, PiError { overrun: true, address: 0x1234_5678 << 3, command: 0xa5, request: 5, kind: 3 });
    }

    #[test]
    fn a_status_without_the_valid_bit_is_no_error() {
        assert_eq!(decode_pi_status0(0x0fff_ffff_ffff_ffff), None);
    }

    #[test]
    fn processor_b_has_its_own_registers() {
        assert_eq!((pi_status0_reg(0), pi_status0_clear_reg(0)), (0x430, 0x438));
        assert_eq!((pi_status0_reg(1), pi_status0_clear_reg(1)), (0x450, 0x458));
    }

    #[test]
    fn the_hub_message_names_the_address_and_type() {
        let v = 1u64 << 63 | 0x800u64 << 25 | 2;
        let s = text(&describe_pi(0x10, v));
        assert_eq!(s, "HAL: Hub error pending 0x10: address 0x4000, command 0x0, request 0, type 2\n");
        assert!(text(&describe_pi(0x10, 0)).contains("no error status latched"));
    }

    #[test]
    fn a_read_of_an_empty_slots_config_space_reports_the_physical_address() {
        // the register held 0x1004600 for the Origin 200 Setup stop: Bridge widget 8's config space, device 3
        let v = 1u64 << 63 | 1 << 62 | 0x100_4600u64 << 25;
        assert_eq!(decode_pi_status0(v).unwrap().address, 0x0802_3000);
        assert!(text(&describe_pi(0, v)).contains("address 0x8023000,"));
    }

    #[test]
    fn the_bus_error_message_names_the_pc() {
        assert_eq!(text(&describe_bus_error_pc(0x8010_a5c4, None)), "HAL: bus error at pc 0x8010a5c4\n");
    }

    #[test]
    fn the_bus_error_message_names_the_image_and_offset() {
        let i = Image { base: 0xf540_0000, offset: 0xa_3484, size: 0x2_0000, time_date_stamp: 0x3456_789a, checksum: 0x1234 };
        assert_eq!(
            text(&describe_bus_error_pc(0xf54a_3484, Some(&i))),
            "HAL: bus error at pc 0xf54a3484 in image 0xf5400000+0xa3484 (size 0x20000, stamp 0x3456789a, checksum 0x1234)\n"
        );
    }

    #[test]
    fn a_trap_frame_word_names_its_offset_and_image() {
        let i = Image { base: 0xf540_0000, offset: 0x1234, size: 0x2_0000, time_date_stamp: 7, checksum: 8 };
        assert_eq!(
            text(&describe_frame_word(0x98, 0xf540_1234, &i)),
            "HAL: trap frame +0x98 = 0xf5401234 in image 0xf5400000+0x1234 (size 0x20000, stamp 0x7, checksum 0x8)\n"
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
