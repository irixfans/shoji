//! ARC restart blocks, one per CPU, chained from the SPB. NT's `HalStartNextProcessor` finds a
//! block with ProcessorReady set, fills its save area and sets ProcessorStart.

pub const SIGNATURE: u32 = 0x4254_5352;
pub const WORDS: usize = 16;
const HEADER_WORDS: usize = 10;
pub const MAX_CPUS: usize = 4;
pub const BYTES: u32 = (WORDS * 4) as u32;
pub const BOOT_STATUS: usize = 7;
pub const READY: u32 = 0x40;
pub const STARTED_AND_FINISHED: u32 = 0x3;

pub struct Blocks {
    pub b: [[u32; WORDS]; MAX_CPUS],
    /// Guest address of `b`, set by `link`.
    base: u32,
}

fn checksum(b: &[u32; WORDS]) -> u32 {
    b.iter().fold(0u32, |s, w| s.wrapping_add(*w)).wrapping_neg()
}

impl Blocks {
    pub const fn new() -> Blocks {
        Blocks { b: [[0; WORDS]; MAX_CPUS], base: 0 }
    }

    pub fn link(&mut self, self_addr: u32) {
        self.base = self_addr + core::mem::offset_of!(Blocks, b) as u32;
    }

    pub fn addr(&self, i: usize) -> u32 {
        self.base + i as u32 * BYTES
    }

    /// Build the block for processor `id` (index `i`) and link it after block `i - 1`.
    pub fn chain(&mut self, i: usize, id: u32, ready: bool) {
        let b = &mut self.b[i];
        *b = [0; WORDS];
        b[0] = SIGNATURE;
        b[1] = BYTES;
        b[2] = 1 | (2 << 16); // Version 1, Revision 2 (two halfwords)
        b[5] = 0; // BootMasterId
        b[6] = id;
        b[BOOT_STATUS] = if ready { READY } else { 0 };
        b[9] = ((WORDS - HEADER_WORDS) * 4) as u32; // SaveAreaLength
        b[8] = checksum(b);
        if i > 0 {
            let next = self.addr(i);
            let p = &mut self.b[i - 1];
            p[3] = next;
            p[8] = 0;
            p[8] = checksum(p);
        }
    }

    /// BootStarted and BootFinished are set just before control goes to the loader.
    pub fn boot_started(&mut self, i: usize) {
        let b = &mut self.b[i];
        b[BOOT_STATUS] |= STARTED_AND_FINISHED;
        b[8] = 0;
        b[8] = checksum(b);
    }
}

impl Default for Blocks {
    fn default() -> Self {
        Blocks::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(b: &[u32; WORDS]) -> bool {
        b.iter().fold(0u32, |s, w| s.wrapping_add(*w)) == 0
    }

    #[test]
    fn blocks_chain_and_every_checksum_sums_to_zero() {
        let mut r = Blocks::new();
        r.link(0x1000);
        r.chain(0, 0, false);
        r.chain(1, 1, true);
        assert_eq!(r.b[0][3], r.addr(1));
        assert!(valid(&r.b[0]) && valid(&r.b[1]));
        r.boot_started(0);
        assert_eq!(r.b[0][BOOT_STATUS] & 3, 3);
        assert!(valid(&r.b[0]));
    }
}
