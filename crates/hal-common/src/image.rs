//! Names a faulting pc by the PE image holding it. The kernel's loaded-module list is not
//! reachable from a HAL (`PsLoadedModuleList` is not an export), so the image's header is found by
//! walking back from the pc to the `MZ` page, and the header's own facts identify the file.

const PAGE: u32 = 0x1000;
/// The longest image searched: a driver is far smaller.
const MAX_PAGES: u32 = 512;

/// The PE image holding an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Image {
    pub base: u32,
    pub offset: u32,
    pub size: u32,
    pub time_date_stamp: u32,
    pub checksum: u32,
}

/// Whether an address can hold an image: kernel space, but not KSEG1, where a read of device space
/// is itself a bus error.
pub fn may_hold_image(a: u32) -> bool {
    a >= 0x8000_0000 && !(0xa000_0000..0xc000_0000).contains(&a)
}

/// Walks back from `addr`'s page to the nearest page that starts a PE header. `valid` says whether
/// a page is mapped (so the walk never faults), `mem` reads one byte of a mapped page.
pub fn image_containing(valid: &impl Fn(u32) -> bool, mem: &impl Fn(u32) -> u8, addr: u32) -> Option<Image> {
    let word = |a: u32| u32::from_le_bytes([mem(a), mem(a + 1), mem(a + 2), mem(a + 3)]);
    let mut page = addr & !(PAGE - 1);
    for _ in 0..MAX_PAGES {
        if !valid(page) {
            return None;
        }
        // e_lfanew at 0x3c, the "PE\0\0" signature there, then the file header (stamp at +8) and the
        // optional header (SizeOfImage at +0x38, CheckSum at +0x40)
        let lfanew = word(page + 0x3c);
        if mem(page) == b'M' && mem(page + 1) == b'Z' && lfanew < PAGE - 0x100 && word(page + lfanew) == 0x0000_4550 {
            let pe = page + lfanew;
            let size = word(pe + 24 + 0x38);
            // an image that does not reach the address is another image's header page, not its own
            return (addr - page < size).then(|| Image {
                base: page,
                offset: addr - page,
                size,
                time_date_stamp: word(pe + 8),
                checksum: word(pe + 24 + 0x40),
            });
        }
        page = page.checked_sub(PAGE)?;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    const BASE: u32 = 0xf540_0000;

    /// A 0x4000-byte image at `BASE` with a PE header, mapped from `BASE` to `BASE + 0x4000`.
    fn image() -> Vec<u8> {
        let mut m = std::vec![0u8; 0x4000];
        m[..2].copy_from_slice(b"MZ");
        m[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        m[0x80..0x84].copy_from_slice(&0x4550u32.to_le_bytes());
        m[0x80 + 8..][..4].copy_from_slice(&0x3456_789au32.to_le_bytes());
        m[0x80 + 24 + 0x38..][..4].copy_from_slice(&0x4000u32.to_le_bytes());
        m[0x80 + 24 + 0x40..][..4].copy_from_slice(&0xabcd_1234u32.to_le_bytes());
        m
    }

    fn find(m: &[u8], addr: u32) -> Option<Image> {
        let valid = |p: u32| p >= BASE && p - BASE < m.len() as u32;
        image_containing(&valid, &|a| m[(a - BASE) as usize], addr)
    }

    #[test]
    fn a_pc_deep_in_an_image_finds_its_header_and_facts() {
        let m = image();
        let want = Image { base: BASE, offset: 0x3484, size: 0x4000, time_date_stamp: 0x3456_789a, checksum: 0xabcd_1234 };
        assert_eq!(find(&m, BASE + 0x3484), Some(want));
        assert_eq!(find(&m, BASE + 0x10).map(|i| i.offset), Some(0x10));
    }

    #[test]
    fn an_unmapped_page_ends_the_walk_without_a_read() {
        let mut m = image();
        m[..2].copy_from_slice(b"ZZ");
        // the walk reaches BASE - 0x1000, which `valid` refuses
        assert_eq!(find(&m, BASE + 0x2000), None);
    }

    #[test]
    fn a_header_whose_image_ends_before_the_address_is_not_the_owner() {
        let mut m = image();
        m[0x80 + 24 + 0x38..][..4].copy_from_slice(&0x2000u32.to_le_bytes());
        assert_eq!(find(&m, BASE + 0x3000), None);
    }

    #[test]
    fn kseg1_and_user_addresses_hold_no_image() {
        assert!(may_hold_image(0x8010_0000) && may_hold_image(0xf54a_2000));
        assert!(!may_hold_image(0xbfd0_03c0) && !may_hold_image(0xa000_0000) && !may_hold_image(0x0040_0000));
    }

    #[test]
    fn a_bad_signature_is_not_a_header() {
        let mut m = image();
        m[0x80] = b'X';
        assert_eq!(find(&m, BASE + 0x100), None);
    }
}
