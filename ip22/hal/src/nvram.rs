//! The PROM's 256-byte settings block and the Ethernet station address in it, and the network node's
//! resource list that carries the address to the Seeq miniport. Pure: no device access, so the HAL's host
//! tests and the Indy stage (`devarc/src/ip22.rs`, by `#[path]`) share one copy.
//!
//! Layout and checksum: the stock PROM's `nvram_checksum` and `nvram_valid` (ip22/prom, pk_c.rs; observed
//! in disassembly) and iris `src/dev/sgi_nvram.rs`. Address at offset 250: Linux `ip22-platform.c`
//! (`EADDR_NVOFS`). The Indy keeps the block in battery RAM, one byte per 32-bit word from 0x1fbe0100;
//! the Indigo2 keeps it in the HPC3's 93CS56, 128 words, high byte first (Linux `ip22_nvram_read`).

pub const LEN: usize = 256;
/// The Indy's battery RAM holds the block one byte per 32-bit word from here (read and written as words, as the PROM does).
pub const BATTERY_RAM: u32 = ds1386::RTC + 0x100;
/// Offset of the Ethernet address in the block.
pub const MAC_OFFSET: usize = 250;
/// Layout revision the Indy and Indigo2 PROMs write (byte 1, low six bits).
pub const REV_IP22: u8 = 8;

/// The checksum: start at 0xa5, xor in every byte but byte 0, rotate left one bit after each odd index.
pub fn checksum(b: &[u8; LEN]) -> u8 {
    let mut v = 0xa5u8;
    for (i, &x) in b.iter().enumerate() {
        if i != 0 {
            v ^= x;
        }
        if i & 1 != 0 {
            v = v.rotate_left(1);
        }
    }
    v
}

/// What the PROM accepts as a settings block: byte 0 is the checksum and byte 1 carries revision 8.
pub fn is_valid(b: &[u8; LEN]) -> bool {
    b[0] == checksum(b) && b[1] & 0x3f == REV_IP22
}

/// The block of the Indigo2's EEPROM, which is 128 words stored high byte first.
pub fn block_from_words(words: &[u16; LEN / 2]) -> [u8; LEN] {
    let mut b = [0u8; LEN];
    for (pair, w) in b.chunks_exact_mut(2).zip(words) {
        pair.copy_from_slice(&w.to_be_bytes());
    }
    b
}

/// Offset of `AutoLoad`, a one-byte `Y` or `N` flag in the block (chips platforms/ip22/prom-environment.md, established).
pub const AUTOLOAD_OFFSET: usize = 178;

/// `AutoLoad` as the ARC value `Yes` or `No` from a valid block, `None` from any other.
pub fn autoload(b: &[u8; LEN]) -> Option<&'static [u8]> {
    is_valid(b).then(|| if b[AUTOLOAD_OFFSET].eq_ignore_ascii_case(&b'y') { &b"Yes"[..] } else { b"No" })
}

/// The station address of a valid block. `None` for an invalid block, and for an address that cannot
/// be one (all zero or with the group bit set, which an erased cell reads as).
pub fn station_address(b: &[u8; LEN]) -> Option<[u8; 6]> {
    let mac: [u8; 6] = b[MAC_OFFSET..].try_into().ok()?;
    (is_valid(b) && mac != [0; 6] && mac[0] & 1 == 0).then_some(mac)
}

/// A `CM_PARTIAL_RESOURCE_LIST` of the Seeq's network node: its register window, the HPC3's Ethernet
/// channels, interrupt level 0 vector 3 and, with an address, a 6-byte device-specific block last. Returns
/// the bytes written to `out`, which holds at least 88. Offsets are the ones `crates/seeq8003`'s
/// `enet_cfg` reads: 8-byte header, 16-byte descriptors, device data after its descriptor.
pub fn net_resources(out: &mut [u8], mac: Option<[u8; 6]>) -> usize {
    fn put(out: &mut [u8], at: usize, v: u32) {
        out[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    let count = 3 + u32::from(mac.is_some());
    put(out, 0, 0x0002_0001);
    put(out, 4, count);
    let mut at = 8;
    // Memory (3) at start/0/length, then interrupt (2) at level/vector/0; share disposition 1 in byte 1.
    for (kind, w) in [(3u32, [hpc3::PHYS + hpc3::Layout::ENET.wd, 0, 0x100]), (3, [hpc3::PHYS + hpc3::Layout::ENET.dma, 0, 0x4000]), (2, [0, 3, 0])] {
        put(out, at, kind | 1 << 8);
        for (j, v) in w.iter().enumerate() {
            put(out, at + 4 + 4 * j, *v);
        }
        at += 16;
    }
    if let Some(m) = mac {
        put(out, at, 5 | 1 << 8);
        put(out, at + 4, 6);
        put(out, at + 8, 0);
        put(out, at + 12, 0);
        out[at + 16..at + 22].copy_from_slice(&m);
        at += 22;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56];

    fn block() -> [u8; LEN] {
        let mut b = [0u8; LEN];
        b[1] = REV_IP22;
        b[MAC_OFFSET..].copy_from_slice(&MAC);
        b[0] = checksum(&b);
        b
    }

    #[test]
    fn checksum_matches_a_hand_computed_block() {
        // Revision 8 alone: byte 0 skipped, rotl; 0xa5 ^ 8 = 0xad, rotl 1 = 0x5b; then 127 more
        // rotates by one with nothing xored in (each odd index only), which is a rotate right by one.
        let mut b = [0u8; LEN];
        b[1] = 8;
        assert_eq!(checksum(&b), 0x5b_u8.rotate_left(127 % 8));
        // A byte at an even index above 0 is xored in before that pair's single rotate.
        b[2] = 0x80;
        let mut v = 0xa5u8;
        v = (v ^ 8).rotate_left(1);
        v = (v ^ 0x80).rotate_left(1);
        for _ in 2..128 {
            v = v.rotate_left(1);
        }
        assert_eq!(checksum(&b), v);
    }

    #[test]
    fn a_block_is_valid_only_with_its_checksum_and_revision() {
        let b = block();
        assert!(is_valid(&b));
        let mut bad = b;
        bad[100] ^= 1;
        assert!(!is_valid(&bad));
        let mut rev = b;
        rev[1] = 9;
        rev[0] = checksum(&rev);
        assert!(!is_valid(&rev), "revision 9 is the Indigo2 Impact's");
        // Only the low six bits of byte 1 are the revision.
        let mut hi = b;
        hi[1] |= 0x40;
        hi[0] = checksum(&hi);
        assert!(is_valid(&hi));
    }

    #[test]
    fn the_address_is_bytes_250_to_255_of_a_valid_block() {
        assert_eq!(station_address(&block()), Some(MAC));
    }

    #[test]
    fn an_erased_or_corrupt_block_gives_no_address() {
        assert_eq!(station_address(&[0xff; LEN]), None);
        assert_eq!(station_address(&[0; LEN]), None);
        let mut b = block();
        b[252] ^= 0x10; // an address bit flipped after the checksum was set
        assert_eq!(station_address(&b), None);
    }

    #[test]
    fn a_valid_block_with_an_unset_address_gives_no_address() {
        for fill in [[0u8; 6], [0xff; 6], [0x09, 0, 0x69, 1, 2, 3]] {
            let mut b = block();
            b[MAC_OFFSET..].copy_from_slice(&fill);
            b[0] = checksum(&b);
            assert!(is_valid(&b));
            assert_eq!(station_address(&b), None, "{fill:02x?}");
        }
    }

    #[test]
    fn autoload_is_the_flag_at_178_of_a_valid_block_and_nothing_otherwise() {
        let mut b = block();
        assert_eq!(autoload(&b), Some(&b"No"[..]), "an empty flag is not Y");
        b[AUTOLOAD_OFFSET] = b'Y';
        b[0] = checksum(&b);
        assert_eq!(autoload(&b), Some(&b"Yes"[..]));
        b[AUTOLOAD_OFFSET] = b'n';
        b[0] = checksum(&b);
        assert_eq!(autoload(&b), Some(&b"No"[..]));
        b[AUTOLOAD_OFFSET] = b'Y';
        assert_eq!(autoload(&b), None, "a block the PROM would reinitialise says nothing");
    }

    #[test]
    fn the_indigo2_eeprom_words_are_high_byte_first() {
        let b = block();
        let mut w = [0u16; LEN / 2];
        for (word, pair) in w.iter_mut().zip(b.chunks_exact(2)) {
            *word = u16::from(pair[0]) << 8 | u16::from(pair[1]);
        }
        assert_eq!(w[125..], [0x0800, 0x6912, 0x3456]);
        assert_eq!(block_from_words(&w), b);
        assert_eq!(station_address(&block_from_words(&w)), Some(MAC));
        // An erased part reads 0xffff everywhere.
        assert_eq!(station_address(&block_from_words(&[0xffff; LEN / 2])), None);
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn the_network_resources_end_with_a_six_byte_block_that_the_miniport_parses() {
        let mut out = [0xaau8; 96];
        let n = net_resources(&mut out, Some(MAC));
        assert_eq!(n, 8 + 3 * 16 + 16 + 6);
        assert_eq!(u32_at(&out, 4), 4);
        // memory 0x1fbd4000/0x100, memory 0x1fb94000/0x4000, interrupt 0/3, device data
        assert_eq!((out[8], u32_at(&out, 12), u32_at(&out, 16), u32_at(&out, 20)), (3, 0x1fbd_4000, 0, 0x100));
        assert_eq!((out[24], u32_at(&out, 28), u32_at(&out, 32), u32_at(&out, 36)), (3, 0x1fb9_4000, 0, 0x4000));
        assert_eq!((out[40], u32_at(&out, 44), u32_at(&out, 48)), (2, 0, 3));
        assert_eq!((out[56], u32_at(&out, 60)), (5, 6));
        assert_eq!(out[72..78], MAC);
    }

    #[test]
    fn the_seeq_miniports_parser_reads_back_the_windows_interrupt_and_address() {
        let mut out = [0u8; 96];
        let n = net_resources(&mut out, Some(MAC));
        let r = seeq8003::enet_cfg::parse(&out[..n]);
        assert_eq!(r.chip, Some((0x1fbd_4000, 0x100)));
        assert_eq!(r.channels, Some((0x1fb9_4000, 0x4000)));
        assert_eq!(r.irq, Some((0, 3)));
        assert_eq!(r.mac, Some(MAC));
        let n = net_resources(&mut out, None);
        assert_eq!(seeq8003::enet_cfg::parse(&out[..n]).mac, None);
    }

    #[test]
    fn no_address_leaves_the_device_block_out() {
        let mut out = [0u8; 96];
        let n = net_resources(&mut out, None);
        assert_eq!(n, 8 + 3 * 16);
        assert_eq!(u32_at(&out, 4), 3);
        assert!((0..3).all(|i| out[8 + 16 * i] != 5));
    }
}
