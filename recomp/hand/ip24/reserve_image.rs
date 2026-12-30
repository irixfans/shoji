//! The little-endian image's code and `.bss` are in pages SGI's list calls free.

/// The first page `recomp-link` unpacks to, and SGI's own data above our `.bss`.
const FROM: u32 = 0x0868_0000;
const TO: u32 = 0x0874_0000;
const FIRMWARE_PERMANENT: u32 = 7;

/// # Safety
/// The memory descriptor list must be built.
pub unsafe fn run() {
    crate::routines::split_descriptor(FROM, ((TO - FROM) / 0x1000) as i32, FIRMWARE_PERMANENT);
}
