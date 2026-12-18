//! Sizes of the miniport's one uncached allocation: the descriptor chain and a bounce buffer.
//! The crash dump's own ScsiPort (diskdump.sys) holds the device extension and the uncached extension in one 8 KiB
//! buffer and returns NULL for a larger ask, so the full bounce buffer is asked for first and a small one after it.
//! It also starts the extension on 8 bytes only, while the HPC3's descriptors need a quadword.

/// Bounce buffer of the first ask: one maximum transfer.
pub const BOUNCE_FULL: u32 = 64 * 1024;
/// Bounce buffer of the second ask. Under a crash dump only small reads (sense data, inquiry) go through it.
pub const BOUNCE_DUMP: u32 = 4096;
/// What the HPC3 needs of a descriptor chain's address.
pub const CHAIN_ALIGN: u32 = 16;
/// The crash dump's whole buffer, from `ScsiPortInitialize` in diskdump.sys of NT 4.0 SP1.
const DUMP_BUFFER: u32 = 8192;

const fn align8(n: u32) -> u32 {
    (n + 7) & !7
}

/// Bytes the crash dump's ScsiPort leaves for the uncached extension after a device extension of `device_extension` bytes.
pub const fn dump_room(device_extension: u32) -> u32 {
    DUMP_BUFFER - align8(align8(device_extension) + 18)
}

/// Bytes to skip from physical address `pa` to the next multiple of `align` (a power of two).
pub const fn pad_to(pa: u32, align: u32) -> u32 {
    pa.wrapping_neg() & (align - 1)
}

/// Whether a read of `len` bytes that needs the bounce buffer fits one of `capacity` bytes.
pub const fn bounce_fits(len: u32, capacity: u32) -> bool {
    len <= capacity
}

/// Bytes of one physical run, given the length `ScsiPortGetPhysicalAddress` reported. The crash dump's copy of it leaves the length
/// untouched for an address in the common buffer (SRB NULL), which is one contiguous allocation, so the whole `left` is the run there.
pub const fn run_len(common_buffer: bool, reported: u32, left: u32) -> u32 {
    if common_buffer || reported > left { left } else { reported }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dump_leaves_the_buffer_less_the_aligned_extension_and_its_header() {
        assert_eq!(dump_room(0), 8192 - 24);
        assert_eq!(dump_room(200), 8192 - 224);
        assert_eq!(dump_room(201), 8192 - 232);
    }

    #[test]
    fn the_full_ask_exceeds_what_the_dump_has_and_the_second_ask_fits_a_generous_extension() {
        let chain = 64 * 16;
        assert!(chain + BOUNCE_FULL > dump_room(0));
        assert!(chain + BOUNCE_DUMP <= dump_room(1024));
    }

    #[test]
    fn the_chain_is_moved_up_to_a_quadword() {
        assert_eq!(pad_to(0x1000, CHAIN_ALIGN), 0);
        assert_eq!(pad_to(0x1008, CHAIN_ALIGN), 8);
        assert_eq!(pad_to(0x100c, CHAIN_ALIGN), 4);
        assert_eq!(pad_to(0x100f, CHAIN_ALIGN), 1);
    }

    #[test]
    fn a_common_buffer_run_does_not_depend_on_the_length_the_port_reported() {
        // the crash dump's port reports nothing there, so the caller's initial 0 comes back
        assert_eq!(run_len(true, 0, 36), 36);
        assert_eq!(run_len(true, 4096, 36), 36);
        assert_eq!(run_len(false, 4096, 36), 36);
        assert_eq!(run_len(false, 12, 36), 12);
        assert_eq!(run_len(false, 0, 36), 0, "a data buffer run of no bytes is still an error");
    }

    #[test]
    fn a_read_longer_than_its_bounce_buffer_is_refused() {
        assert!(bounce_fits(36, BOUNCE_DUMP));
        assert!(bounce_fits(BOUNCE_DUMP, BOUNCE_DUMP));
        assert!(!bounce_fits(BOUNCE_DUMP + 1, BOUNCE_DUMP));
        assert!(bounce_fits(BOUNCE_FULL, BOUNCE_FULL));
    }
}
