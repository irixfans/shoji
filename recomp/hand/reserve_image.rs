//! The little-endian image's part above the tile pool is in pages SGI's list calls FirmwareTemporary.

extern "C" {
    static recomp_high_start: u8;
    static recomp_bss_end: u8;
}

const FIRMWARE_PERMANENT: u32 = 7;

/// # Safety
/// The memory descriptor list must be built.
pub unsafe fn run() {
    let start = core::ptr::addr_of!(recomp_high_start) as u32 & 0x1fff_ffff;
    let end = core::ptr::addr_of!(recomp_bss_end) as u32 & 0x1fff_ffff;
    if end > start {
        crate::routines::split_descriptor(start, (end - start).div_ceil(0x1000) as i32, FIRMWARE_PERMANENT);
    }
}
